//! Inteligencia de los bots (soldados y zombis) que maneja el servidor.
//!
//! Cada bot produce, tick a tick, el mismo `Cmd` que mandaría un jugador:
//! así se mueven, apuntan y disparan con la misma simulación. Las decisiones
//! (a quién atacar, dónde cubrirse, cuándo flanquear o lanzar una granada)
//! se toman unas pocas veces por segundo.

use crate::math::*;
use crate::net::{bomb_state, flag_state, hq_state, FlagInfo, Mode, Phase};
use crate::sim::*;
use crate::world::World;

/// Un jugador tal y como lo ve un bot.
#[derive(Clone, Debug)]
pub struct PView {
    pub id: u8,
    pub team: u8,
    pub alive: bool,
    pub pos: V3,
    pub eye: V3,
    pub crouch: f32,
    pub zombie: bool,
    pub bot: bool,
    pub yaw: f32,
    pub carrying: bool,
    /// Ametralladora fija que usa (255: ninguna)
    pub mounted: u8,
    /// Lo rápido que se mueve (0..1)
    pub moving: f32,
}

/// Lo que sabe un bot de la partida en este tick.
pub struct BotView {
    pub mode: Mode,
    pub phase: Phase,
    pub teams: bool,
    pub players: Vec<PView>,
    /// (posición, mecha restante, equipo de quien la lanzó)
    pub grenades: Vec<(V3, f32, u8)>,
    /// Disparos del último segundo: (tirador, origen)
    pub shots: Vec<(u8, V3)>,
    pub flags: [FlagInfo; 2],
    pub flag_bases: [V3; 2],
    pub bomb_state: u8,
    pub bomb_site: u8,
    pub bomb_sites: [V3; 2],
    pub attackers: u8,
    pub hq_state: u8,
    pub hq_pos: V3,
    /// Nubes de humo activas (centro)
    pub smokes: Vec<V3>,
    /// Zombis: la casa que se defiende (ver `Server::pick_den`)
    pub den: Option<[f32; 4]>,
    /// Lluvia (0 a 1): con ella se ve menos, como le pasa a la gente
    pub rain: f32,
}

impl BotView {
    /// ¿Tapa el humo la línea entre dos puntos?
    pub fn smoke_blocks(&self, a: V3, b: V3) -> bool {
        let r = crate::server::SMOKE_RADIUS * 0.8;
        self.smokes.iter().any(|&c| {
            let c = c + V3::UP * 1.5;
            let d = b - a;
            let t = ((c - a).dot(d) / d.len_sq().max(1e-6)).clamp(0.0, 1.0);
            (a + d * t).dist(c) < r
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Plan {
    /// Ir hacia el objetivo del modo (o patrullar)
    Advance,
    /// Ponerse a cubierto en `at` hasta `until`
    Cover { at: V3, until: f32 },
    /// Rodear al enemigo por un lado
    Flank { at: V3, until: f32 },
    /// Huir de una granada
    Evade { at: V3, until: f32 },
    /// Ir a la ametralladora fija `k` y quedarse en ella
    Gun { k: u8, until: f32 },
}

pub struct Brain {
    pub skill: f32,
    pub zombie: bool,
    pub zombie_speed: f32,
    pub zombie_sprint: bool,
    /// Va arrastrándose
    pub zombie_crawls: bool,
    /// Puerta o ventana por la que quiere pasar el zombi (ver `World::gaps`)
    pub gap: Option<usize>,
    /// Dónde estaba y desde cuándo no se mueve de ahí, por si se ha quedado encajado
    pub parked: (V3, f32),
    /// La persona a la que sigue porque se lo ha pedido
    pub follow: Option<u8>,
    /// Frase que gritar al equipo (la recoge el servidor)
    pub say: Option<String>,
    rng: Rng,
    seq: u32,
    t: f32,
    yaw: f32,
    pitch: f32,
    initialized: bool,
    plan: Plan,
    goal: V3,
    next: V3,
    repath: f32,
    think_t: f32,
    target: Option<u8>,
    seen_for: f32,
    last_known: Option<(V3, f32)>,
    aim_err: V3,
    burst: f32,
    pause: f32,
    strafe: f32,
    strafe_t: f32,
    crouch_t: f32,
    /// Segundos que le quedan tumbado
    prone_t: f32,
    nade_cd: f32,
    say_cd: f32,
    stuck_t: f32,
    stuck_from: V3,
    unstick: f32,
    wander: Option<V3>,
    wander_t: f32,
    role: u8,
    prev_health: f32,
    hurt_t: f32,
    /// Llevaba la bandera la última vez que decidió a dónde ir
    had_flag: bool,
    /// Ya está delante del hueco por el que va a pasar
    lined: bool,
    /// Hueco al que va a clavar tablones
    nail: Option<usize>,
    /// A quién está empezando a ver y cuánto (llega a 0,35 para reaccionar)
    noticing: Option<(u8, f32)>,
    /// Rodeo hacia el objetivo (por un flanco) y si ya se ha pasado por él
    via: Option<V3>,
    via_done: bool,
    /// Cuándo puede volver a pensar en una ametralladora fija
    gun_after: f32,
    /// Guiando la escuadra: hasta cuándo espera a los demás y cuándo puede volver a hacerlo
    wait_until: f32,
    wait_after: f32,
}

const FOV_COS: f32 = 0.35;
/// Cuánto se aguanta en una ametralladora sin ver a nadie
const GUN_PATIENCE: f32 = 18.0;

/// Paso de un zombi de la oleada `wave` (fracción de la carrera o del andar de una
/// persona, y si corre), con `luck` de 0 a 1. Al principio se arrastran; luego cada vez
/// más trotan y, desde la octava, alguno corre: más que quien anda, menos que quien esprinta.
pub fn zombie_pace(wave: u16, luck: f32) -> (f32, bool) {
    let w = wave as f32;
    let runs = ((w - 7.0) * 0.04).clamp(0.0, 0.25);
    let trots = ((w - 3.0) * 0.08).clamp(0.0, 0.50);
    if luck < runs {
        (0.75, true)
    } else if luck < runs + trots {
        (0.85, false)
    } else {
        ((0.46 + 0.02 * w).min(0.68), false)
    }
}

impl Brain {
    pub fn new(skill: f32, zombie: bool, seed: u64) -> Brain {
        let mut rng = Rng::new(seed.max(1));
        let role = rng.index(4) as u8;
        Brain {
            skill,
            zombie,
            zombie_speed: 0.6,
            zombie_sprint: false,
            zombie_crawls: false,
            gap: None,
            parked: (V3::ZERO, 0.0),
            follow: None,
            say: None,
            seq: 0,
            t: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            initialized: false,
            plan: Plan::Advance,
            goal: V3::ZERO,
            next: V3::ZERO,
            repath: 0.0,
            think_t: 0.0,
            target: None,
            seen_for: 0.0,
            last_known: None,
            aim_err: V3::ZERO,
            burst: 0.0,
            pause: 0.0,
            strafe: 0.0,
            strafe_t: 0.0,
            crouch_t: 0.0,
            prone_t: 0.0,
            nade_cd: rng.range(4.0, 10.0),
            say_cd: rng.range(2.0, 8.0),
            stuck_t: 0.0,
            stuck_from: V3::ZERO,
            unstick: 0.0,
            wander: None,
            wander_t: 0.0,
            role,
            prev_health: MAX_HEALTH,
            hurt_t: 99.0,
            had_flag: false,
            lined: false,
            nail: None,
            via: None,
            via_done: false,
            noticing: None,
            gun_after: rng.range(0.0, 20.0),
            wait_until: 0.0,
            wait_after: 0.0,
            rng,
        }
    }

    fn shout_any(&mut self, opts: &[&str]) {
        let k = self.rng.index(opts.len());
        self.shout(opts[k]);
    }

    fn shout(&mut self, text: &str) {
        if self.say_cd <= 0.0 && !self.zombie {
            self.say = Some(text.to_string());
            self.say_cd = self.rng.range(7.0, 14.0);
        }
    }

    /// Genera el comando de este tick.
    #[allow(clippy::too_many_arguments)]
    pub fn think(&mut self, me: u8, v: &BotView, world: &World, ps: &PState, alive: bool, health: f32, tick: u32) -> Cmd {
        let dt = DT;
        self.t += dt;
        self.seq += 1;
        self.say_cd -= dt;
        self.nade_cd -= dt;
        let mut cmd = Cmd { seq: self.seq, view_tick: tick, yaw: self.yaw, pitch: self.pitch, fwd: 0, strafe: 0, buttons: 0, slot: ps.slot };
        if !alive {
            self.initialized = false;
            self.via = None;
            self.via_done = false;
            self.target = None;
            self.follow = None;
            self.plan = Plan::Advance;
            self.prev_health = MAX_HEALTH;
            return cmd;
        }
        if !self.initialized {
            self.initialized = true;
            self.yaw = ps.yaw;
            self.pitch = 0.0;
            self.goal = ps.pos;
            self.next = ps.pos;
            self.repath = 0.0;
            self.stuck_from = ps.pos;
            self.stuck_t = 0.0;
        }
        if health < self.prev_health - 0.5 {
            self.hurt_t = 0.0;
        }
        self.hurt_t += dt;
        self.prev_health = health;

        let my_team = v.players.iter().find(|p| p.id == me).map(|p| p.team).unwrap_or(0);
        let eye = ps.eye();
        let is_enemy = |p: &PView| p.id != me && p.alive && (!v.teams || p.team != my_team);

        // ---- Percepción ----
        // Como una persona: se ve peor lo lejano, lo quieto, lo agachado y lo
        // que asoma poco; las copas de los árboles y el humo tapan. Y cada
        // arma tiene su alcance: con un subfusil no se dispara a 100 m.
        let fwd = V3::from_yaw_pitch(self.yaw, self.pitch);
        let def_now = ps.gun();
        let max_d = match def_now.kind {
            GunKind::Pistol => 25.0,
            GunKind::Smg => 38.0,
            GunKind::Shotgun => 18.0,
            GunKind::Sniper => 100.0,
            GunKind::Support => 55.0,
            GunKind::Mounted => 70.0,
            _ => 60.0,
        } * (1.0 - 0.35 * v.rain);
        let mut best: Option<(u8, f32, V3, f32)> = None;
        for p in v.players.iter().filter(|p| is_enemy(p)) {
            let chest = p.pos + V3::UP * stance(1.25, 0.8, 0.25, p.crouch);
            let d = eye.dist(chest);
            if d > max_d {
                continue;
            }
            let dir = (chest - eye) / d.max(0.01);
            let in_fov = dir.dot(fwd) > FOV_COS || d < 6.0 || self.zombie;
            if !in_fov {
                continue;
            }
            let pts = [p.eye, chest, p.pos + V3::UP * stance(0.85, 0.55, 0.2, p.crouch)];
            let vis = pts.iter().filter(|&&q| world.sight(eye, q) && !v.smoke_blocks(eye, q)).count();
            if vis == 0 {
                continue;
            }
            let shooting = v.shots.iter().any(|s| s.0 == p.id);
            let ease = (vis as f32 / 3.0)
                * (1.5 - d / 32.0).clamp(0.06, 1.5)
                * (0.55 + 0.45 * p.moving.max(if shooting { 1.0 } else { 0.0 }) + if shooting { 0.8 } else { 0.0 })
                * stance(1.0, 0.6, 0.35, p.crouch);
            // Preferir al más cercano y al que ya teníamos
            let score = d - if Some(p.id) == self.target { 8.0 } else { 0.0 };
            if best.map(|b| score < b.1).unwrap_or(true) {
                best = Some((p.id, score, chest, ease));
            }
        }
        // Hay que fijarse en alguien antes de reaccionar
        let best = match best {
            Some((id, sc, chest, ease)) => {
                if self.noticing.map(|n| n.0) != Some(id) {
                    self.noticing = Some((id, 0.0));
                }
                let n = self.noticing.as_mut().unwrap();
                n.1 += DT * ease * (0.8 + 0.6 * self.skill);
                if n.1 >= 0.35 || Some(id) == self.target {
                    Some((id, sc, chest))
                } else {
                    None
                }
            }
            None => {
                if let Some(n) = self.noticing.as_mut() {
                    n.1 -= DT * 0.5;
                    if n.1 <= 0.0 {
                        self.noticing = None;
                    }
                }
                None
            }
        };
        // Oído: disparos enemigos cercanos
        for &(sh, from) in &v.shots {
            if let Some(p) = v.players.iter().find(|p| p.id == sh) {
                if is_enemy(p) && from.dist(eye) < 55.0 && best.is_none() {
                    self.last_known = Some((p.pos, 0.0));
                }
            }
        }
        match best {
            Some((id, _, chest)) => {
                if self.target != Some(id) {
                    self.target = Some(id);
                    self.seen_for = 0.0;
                    // El primer disparo va desviado (más cuanto más lejos); se corrige con el tiempo
                    let e = ((1.0 - self.skill) * 1.2 + 0.3) * (1.0 + eye.dist(chest) / 20.0);
                    self.aim_err = v3(self.rng.range(-e, e), self.rng.range(-e * 0.6, e * 0.6), self.rng.range(-e, e));
                }
                self.seen_for += dt;
                self.last_known = Some((chest - V3::UP * 1.2, 0.0));
            }
            None => {
                self.target = None;
                self.seen_for = 0.0;
            }
        }
        if let Some((p, age)) = self.last_known {
            self.last_known = if age > 12.0 { None } else { Some((p, age + dt)) };
        }
        let mut target = self.target.and_then(|id| v.players.iter().find(|p| p.id == id).cloned());
        // Quien va a por la bandera no se para a pelear con quien está lejos: si no, no llega nadie
        let runner = v.mode == Mode::Ctf && v.phase == Phase::Playing && !self.zombie && keeper(my_team, v) != Some(me);
        if runner && self.hurt_t > 1.0 && target.as_ref().is_some_and(|t| t.pos.dist(ps.pos) > RUNNER_FIGHT) {
            target = None;
            self.last_known = None;
        }

        if self.zombie {
            return self.think_zombie(cmd, v, world, ps, my_team, target);
        }

        if let Some(t) = world.turrets.get(ps.mounted as usize) {
            return self.man_gun(cmd, v, ps, t, target);
        }

        // ---- Decisiones (unas cuatro veces por segundo) ----
        self.think_t -= dt;
        if self.think_t <= 0.0 {
            self.think_t = self.rng.range(0.2, 0.35);
            // Granadas a los pies: huir
            if let Some(&(gp, fuse, _)) = v.grenades.iter().find(|g| g.0.dist(ps.pos) < 6.5 && g.1 < 2.8) {
                let away = (ps.pos - gp).flat();
                let away = if away.len() < 0.1 { V3::from_yaw(self.yaw) } else { away.norm() };
                let at = self.free_point(world, ps.pos + away * 8.0, ps.pos);
                self.plan = Plan::Evade { at, until: self.t + fuse + 0.4 };
                self.shout("¡Granada! ¡A cubierto!");
            }
            let reloading = ps.reload_t > 0.0;
            // Defendiendo una casa no se sale de ella
            let guard = v.den.is_some() && self.follow.is_none();
            let in_combat = !guard && target.is_some() || !guard && self.last_known.map(|l| l.1 < 3.0).unwrap_or(false);
            match self.plan {
                Plan::Evade { until, .. } if self.t < until => {}
                Plan::Cover { until, .. } if self.t < until && (health < 85.0 || reloading) => {}
                Plan::Flank { until, at } if self.t < until && ps.pos.dist_flat(at) > 2.0 && target.is_none() => {}
                Plan::Gun { until, k } if self.t < until && health > 55.0 && target.as_ref().map_or(true, |t| t.pos.dist(ps.pos) > 12.0) && gun_free(v, world, me, k) => {}
                _ => {
                    self.plan = Plan::Advance;
                    if target.is_none() && !runner && !guard && self.follow.is_none() && self.t > self.gun_after {
                        self.gun_after = self.t + 6.0;
                        if let Some(k) = self.pick_gun(me, my_team, v, world, ps) {
                            self.plan = Plan::Gun { k, until: self.t + 15.0 };
                            self.gun_after = self.t + 60.0;
                        }
                    }
                    // Herido o recargando en pleno combate: buscar cobertura
                    if in_combat && (health < 55.0 && self.hurt_t < 2.0 || reloading && target.is_some()) {
                        if let Some(threat) = target.as_ref().map(|t| t.eye).or(self.last_known.map(|l| l.0 + V3::UP * 1.5)) {
                            if let Some(at) = self.find_cover(world, ps.pos, threat) {
                                self.plan = Plan::Cover { at, until: self.t + self.rng.range(2.5, 5.0) };
                            }
                        }
                    } else if target.is_none() {
                        if let Some((lk, age)) = self.last_known {
                            // Enemigo escondido: granada o flanqueo
                            let d = lk.dist_flat(ps.pos);
                            if age > 0.8 && age < 6.0 && d > 8.0 && d < 28.0 && ps.grenades > 0 && self.nade_cd <= 0.0 && self.rng.chance(0.35 + 0.3 * self.skill) {
                                let friends_near = v.players.iter().any(|p| p.alive && p.id != me && p.team == my_team && v.teams && p.pos.dist(lk) < 6.0);
                                if !friends_near {
                                    let (yaw, pitch) = throw_angles(eye, lk + V3::UP * 0.3);
                                    self.yaw = yaw;
                                    self.pitch = pitch;
                                    cmd.yaw = yaw;
                                    cmd.pitch = pitch;
                                    cmd.buttons |= btn::GRENADE;
                                    self.nade_cd = self.rng.range(10.0, 18.0);
                                    self.shout_any(&["¡Granada va!", "¡Fuego en el agujero!", "¡Granada!"]);
                                    return cmd;
                                }
                            }
                            if !runner && !guard && age > 2.0 && age < 8.0 && self.follow.is_none() && self.rng.chance(0.25) {
                                let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                                let to = (lk - ps.pos).flat().norm();
                                let perp = to.cross(V3::UP).norm() * side;
                                let at = self.free_point(world, lk + perp * 12.0 - to * 4.0, ps.pos);
                                self.plan = Plan::Flank { at, until: self.t + 12.0 };
                                self.shout(if side > 0.0 { "¡Flanqueo por la derecha!" } else { "¡Flanqueo por la izquierda!" });
                            }
                        }
                    }
                }
            }
            // A dónde ir
            self.goal = match self.plan {
                Plan::Cover { at, .. } | Plan::Flank { at, .. } | Plan::Evade { at, .. } => at,
                Plan::Gun { k, .. } => world.turrets[k as usize].stand,
                Plan::Advance => self.advance(me, my_team, v, world, ps),
            };
        }

        // ---- Apuntar ----
        let mut wants_fire = false;
        let mut ads = false;
        let def = ps.gun();
        if let Some(t) = &target {
            let d = eye.dist(t.eye);
            // La cabeza a veces, si es bueno
            let head = self.skill > 0.6 && d < 40.0 && (self.seq / 90) % 3 == 0;
            let aim_at = if head { t.eye + V3::UP * 0.02 } else { t.pos + V3::UP * stance(1.15, 0.75, 0.22, t.crouch) };
            self.aim_err = self.aim_err * (1.0 - dt * (0.5 + 1.6 * self.skill)).max(0.0);
            // Pulso: nadie apunta perfecto, y menos a lo lejos
            let jit = (1.0 - 0.8 * self.skill) * 0.012 * d;
            let ph = self.t + self.role as f32 * 1.7;
            let goal = aim_at + self.aim_err + v3((ph * 3.1).sin(), (ph * 2.3).sin() * 0.6, (ph * 2.7).cos()) * jit;
            let dir = (goal - eye).norm();
            self.turn_to(dir.yaw(), dir.y.clamp(-1.0, 1.0).asin(), 2.5 + 6.0 * self.skill);
            let err = angle_between(V3::from_yaw_pitch(self.yaw, self.pitch), dir);
            let react = 0.75 - 0.5 * self.skill;
            let tolerance = 0.03 + 0.5 / d.max(2.0);
            if self.seen_for > react && err < tolerance && ps.reload_t <= 0.0 {
                wants_fire = true;
            }
            ads = d > 14.0 || def.kind == GunKind::Sniper;
        } else if let Some((lk, age)) = self.last_known {
            if age < 4.0 {
                let dir = (lk + V3::UP * 1.3 - eye).norm();
                self.turn_to(dir.yaw(), dir.y.asin() * 0.5, 3.0);
            }
        }

        // ---- Moverse ----
        let in_cover = matches!(self.plan, Plan::Cover { at, .. } if ps.pos.dist_flat(at) < 1.0);
        let mut move_dir = V3::ZERO;
        self.repath -= dt;
        if self.repath <= 0.0 || self.next.dist_flat(ps.pos) < 0.8 {
            self.repath = 0.5;
            self.next = world.nav_target(ps.pos, self.goal);
        }
        let to_next = (self.next - ps.pos).flat();
        let arrived = self.goal.dist_flat(ps.pos) < if self.nail.is_some() { 0.3 } else { 1.2 };
        if !arrived && to_next.len() > 0.3 {
            move_dir = to_next.norm();
        }
        // En combate: moverse de lado a lado y a veces agacharse
        if target.is_some() && !in_cover && !matches!(self.plan, Plan::Evade { .. }) {
            self.strafe_t -= dt;
            if self.strafe_t <= 0.0 {
                self.strafe_t = self.rng.range(0.5, 1.4);
                self.strafe = [-1.0, 0.0, 1.0][self.rng.index(3)];
                self.crouch_t = if !runner && self.rng.chance(0.25) { self.rng.range(1.0, 2.5) } else { 0.0 };
                // De lejos y con un arma larga, a veces se tumba si desde el suelo lo sigue viendo
                let long = matches!(def.kind, GunKind::Rifle | GunKind::Semi | GunKind::Sniper | GunKind::Support);
                if let Some(t) = target.as_ref().filter(|t| long && !runner && self.prone_t <= 0.0 && t.pos.dist(ps.pos) > 20.0) {
                    if self.rng.chance(0.4) && world.sight(ps.pos + V3::UP * PRONE_EYE, t.eye) {
                        self.prone_t = self.rng.range(3.0, 6.0);
                    }
                }
            }
            let d = target.as_ref().map(|t| t.pos.dist(ps.pos)).unwrap_or(30.0);
            // A distancia, no avanzar en campo abierto: disparar. Salvo si hay
            // un objetivo que tomar: entonces se sigue avanzando mientras se dispara
            let pushing = (self.follow.is_some() || matches!(v.mode, Mode::Ctf | Mode::Sd | Mode::Hq)) && self.goal.dist_flat(ps.pos) > 12.0;
            if !pushing && (d < 45.0 && !matches!(def.kind, GunKind::Smg | GunKind::Shotgun) || d < if def.kind == GunKind::Shotgun { 6.0 } else { 12.0 }) {
                move_dir = move_dir * 0.3;
            } else if pushing {
                move_dir = move_dir * 0.85;
            }
            move_dir = move_dir + V3::right_of_yaw(self.yaw) * self.strafe * 0.8;
        } else if target.is_none() && self.last_known.is_none() && move_dir.len() > 0.1 {
            // Mirar hacia donde se camina
            self.turn_to(move_dir.yaw(), 0.0, 4.0);
        } else if target.is_none() && self.last_known.is_none() && self.follow.is_some() {
            // Parado junto a quien sigue: vigila a los lados
            self.turn_to(self.yaw + (self.t * 0.6 + self.role as f32).sin(), 0.0, 0.7);
        }
        self.crouch_t -= dt;
        self.prone_t -= dt;
        // Se levanta si se queda sin blanco, si se le echan encima o si hay que huir
        if target.as_ref().map_or(true, |t| t.pos.dist(ps.pos) < 12.0) || matches!(self.plan, Plan::Evade { .. }) {
            self.prone_t = 0.0;
        }
        let prone = self.prone_t > 0.0;
        if prone {
            move_dir = V3::ZERO;
            self.stuck_t = 0.0;
        }
        let crouch = in_cover && ps.reload_t > 0.0 || in_cover && target.is_none() || self.crouch_t > 0.0 || ps.busy;

        // Atascado: saltar y probar otro camino
        self.stuck_t += dt;
        if self.stuck_t > 1.5 {
            let boards = world.gap_near(ps.pos).filter(|&k| world.planks[k] > 0 && self.nail != Some(k));
            if let Some(k) = boards.filter(|_| move_dir.len() > 0.2 && ps.pos.dist_flat(self.stuck_from) < 0.5) {
                // Le corta el paso lo tapiado: a culatazos
                self.yaw = (world.gaps[k].foot(0.0) - ps.pos).flat().yaw();
                self.pitch = 0.0;
                cmd.buttons |= btn::MELEE;
            } else if move_dir.len() > 0.2 && ps.pos.dist_flat(self.stuck_from) < 0.5 {
                self.unstick = 1.0;
                self.wander = Some(self.random_waypoint(world));
                self.repath = 0.0;
            }
            self.stuck_t = 0.0;
            self.stuck_from = ps.pos;
        }
        if self.unstick > 0.0 {
            self.unstick -= dt;
            cmd.buttons |= btn::JUMP;
            move_dir = move_dir + V3::right_of_yaw(self.yaw) * 0.7;
        }

        if move_dir.len() > 0.05 {
            let m = if move_dir.len() > 1.0 { move_dir.norm() } else { move_dir };
            let f = V3::from_yaw(self.yaw);
            let r = V3::right_of_yaw(self.yaw);
            cmd.fwd = Cmd::axis(m.dot(f));
            cmd.strafe = Cmd::axis(m.dot(r));
            let far = self.goal.dist_flat(ps.pos) > if self.follow.is_some() { 6.0 } else { 15.0 };
            if target.is_none() && far && !crouch || matches!(self.plan, Plan::Evade { .. }) {
                cmd.buttons |= btn::SPRINT;
            }
        }
        if crouch {
            cmd.buttons |= btn::CROUCH;
        }
        if prone {
            cmd.buttons |= btn::PRONE;
        }

        if let Plan::Gun { k, .. } = self.plan {
            if world.turrets[k as usize].stand.dist(ps.pos) < 1.3 && ps.grounded && !ps.busy {
                cmd.buttons |= btn::MOUNT;
                self.wander_t = GUN_PATIENCE;
                self.plan = Plan::Advance;
                self.shout_any(&["¡Yo os cubro con la ametralladora!", "¡Ametralladora lista!"]);
            }
        }

        // Objetivos de modo que piden mantener «usar»
        if self.wants_use(my_team, v, ps) && target.is_none() {
            cmd.buttons |= btn::USE;
            cmd.fwd = 0;
            cmd.strafe = 0;
        }

        // Clavar tablones, si no hay un zombi ya encima y sin pisar el marco, que estorba
        if let Some(g) = self.nail.map(|k| world.gaps[k]) {
            let calm = target.as_ref().is_none_or(|t| t.pos.dist(ps.pos) > 9.0);
            if calm && self.follow.is_none() && g.foot(0.0).dist_flat(ps.pos) < 1.5 && ps.pos.y < 1.0 && (ps.pos - g.foot(0.0)).dot(g.out) < -0.58 {
                cmd.buttons |= btn::USE;
                cmd.fwd = 0;
                cmd.strafe = 0;
                self.stuck_t = 0.0;
                self.turn_to(g.out.yaw(), 0.0, 6.0);
                wants_fire = false;
            }
        }

        // ---- Culatazo si está encima ----
        if let Some(t) = &target {
            if t.pos.dist_flat(ps.pos) < 1.5 && ps.melee_t <= 0.0 && self.rng.chance(0.15) {
                cmd.buttons |= btn::MELEE;
            }
        }
        // ---- Disparar ----
        if wants_fire {
            if def.auto {
                // Ráfagas a distancia, fuego continuo de cerca
                let d = target.as_ref().map(|t| t.pos.dist(ps.pos)).unwrap_or(10.0);
                if self.pause > 0.0 {
                    self.pause -= dt;
                } else {
                    self.burst += dt;
                    cmd.buttons |= btn::FIRE;
                    if d > 15.0 && self.burst > self.rng.range(0.25, 0.6) {
                        self.burst = 0.0;
                        self.pause = self.rng.range(0.15, 0.4);
                    }
                }
            } else {
                // Tiro a tiro: con una pausa humana entre disparos
                self.pause -= dt;
                if self.pause <= 0.0 {
                    cmd.buttons |= btn::FIRE | btn::FIRE_PRESSED;
                    self.pause = def.interval + self.rng.range(0.25, 0.7) * (1.3 - 0.6 * self.skill);
                }
            }
            if ads {
                cmd.buttons |= btn::ADS;
            }
        } else if ads && target.is_some() {
            cmd.buttons |= btn::ADS;
        }
        // Recargar en calma; sacar otra arma si se acaba la munición
        let a = ps.ammo[ps.slot as usize];
        if target.is_none() && a.mag * 3 < def.mag && a.reserve > 0 && ps.reload_t <= 0.0 {
            cmd.buttons |= btn::RELOAD;
        }
        cmd.slot = ps.slot_for(ps.slot);
        cmd.yaw = self.yaw;
        cmd.pitch = self.pitch;
        cmd
    }

    /// Ametralladora libre a mano, si merece la pena: una por equipo, y no quien lleva la bandera.
    fn pick_gun(&mut self, me: u8, team: u8, v: &BotView, world: &World, ps: &PState) -> Option<u8> {
        let mine = |p: &&PView| p.alive && v.teams && p.team == team;
        let busy = v.players.iter().filter(mine).any(|p| p.mounted != NO_TURRET || p.id == me && p.carrying);
        if v.phase != Phase::Playing || busy || !self.rng.chance(0.5) {
            return None;
        }
        // Con bandos, la del suyo: las otras miran hacia él
        let ours = |side: u8| !matches!(v.mode, Mode::Tdm | Mode::Ctf | Mode::Sd | Mode::Hq) || side == ps.side;
        (0..world.turrets.len() as u8)
            .filter(|&k| ours(world.turrets[k as usize].side) && gun_free(v, world, me, k))
            .map(|k| (k, world.turrets[k as usize].stand.dist(ps.pos)))
            .filter(|g| g.1 < 30.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|g| g.0)
    }

    /// En la ametralladora: barre el arco, dispara a ráfagas y la deja si lo rodean, si le
    /// cae una granada o si pasa un rato sin ver a nadie (por ejemplo, porque lo ciega el humo).
    fn man_gun(&mut self, mut cmd: Cmd, v: &BotView, ps: &PState, t: &crate::world::Turret, target: Option<PView>) -> Cmd {
        let eye = ps.eye();
        self.stuck_t = 0.0;
        self.stuck_from = ps.pos;
        self.wander_t -= DT;
        let in_arc = |p: V3| wrap_angle((p - eye).yaw() - t.yaw).abs() < MOUNT_ARC;
        let flanked = target.as_ref().is_some_and(|p| !in_arc(p.eye) || p.pos.dist(ps.pos) < 5.0)
            || target.is_none() && self.hurt_t < 0.1 && self.last_known.map_or(true, |l| !in_arc(l.0));
        let grenade = v.grenades.iter().any(|g| g.0.dist(ps.pos) < 6.5 && g.1 < 2.8);
        if flanked || grenade || self.wander_t <= 0.0 {
            cmd.buttons |= btn::MOUNT;
            self.gun_after = self.t + 45.0;
            self.think_t = 0.0;
        } else if let Some(p) = &target {
            self.wander_t = GUN_PATIENCE;
            let d = eye.dist(p.eye);
            self.aim_err = self.aim_err * (1.0 - DT * (0.5 + 1.6 * self.skill)).max(0.0);
            let jit = (1.0 - 0.8 * self.skill) * 0.014 * d;
            let goal = p.pos + V3::UP * stance(1.15, 0.75, 0.22, p.crouch) + self.aim_err + v3((self.t * 3.1).sin(), (self.t * 2.3).sin() * 0.6, (self.t * 2.7).cos()) * jit;
            let dir = (goal - eye).norm();
            self.turn_to(dir.yaw(), dir.y.clamp(-1.0, 1.0).asin(), 1.5 + 2.5 * self.skill);
            let err = angle_between(V3::from_yaw_pitch(self.yaw, self.pitch), dir);
            self.pause -= DT;
            if self.seen_for > 0.9 - 0.5 * self.skill && err < 0.05 + 0.5 / d.max(2.0) && self.pause <= 0.0 {
                cmd.buttons |= btn::FIRE;
                self.burst += DT;
                // Ráfagas, y más descanso cuanto más caliente
                if self.burst > 0.9 || ps.heat > 0.85 {
                    self.burst = 0.0;
                    self.pause = self.rng.range(0.4, 0.8) + ps.heat;
                }
            }
        } else {
            let look = match self.last_known.filter(|l| l.1 < 4.0 && in_arc(l.0)) {
                Some((lk, _)) => (lk + V3::UP * 1.2 - eye).yaw(),
                None => t.yaw + (self.t * 0.5).sin() * 0.7,
            };
            self.turn_to(look, 0.0, 1.0);
        }
        // El arma no gira más allá de su tope, y la cabeza tampoco
        self.yaw = wrap_angle(t.yaw + wrap_angle(self.yaw - t.yaw).clamp(-MOUNT_ARC, MOUNT_ARC));
        cmd.yaw = self.yaw;
        cmd.pitch = self.pitch;
        cmd
    }

    fn think_zombie(&mut self, mut cmd: Cmd, v: &BotView, world: &World, ps: &PState, my_team: u8, target: Option<PView>) -> Cmd {
        // Va a por el vivo más cercano, lo vea o no
        let prey = target.or_else(|| {
            v.players
                .iter()
                .filter(|p| p.alive && !p.zombie && p.team != my_team)
                .min_by(|a, b| a.pos.dist(ps.pos).partial_cmp(&b.pos.dist(ps.pos)).unwrap_or(std::cmp::Ordering::Equal))
                .cloned()
        });
        if self.zombie_crawls {
            cmd.buttons |= btn::PRONE;
        }
        let Some(prey) = prey else { return cmd };
        let d = prey.pos.dist_flat(ps.pos);
        self.pick_gap(world, ps.pos, prey.pos);
        // En llano: saltar en el sitio no es avanzar
        self.parked = if self.parked.0.dist_flat(ps.pos) > 1.5 || d < 4.0 { (ps.pos, 0.0) } else { (self.parked.0, self.parked.1 + DT) };
        self.repath -= DT;
        let mut at_boards = false;
        if let Some(g) = self.gap.map(|k| world.gaps[k]) {
            // Por qué lado está: el de la casa, que en mitad del hueco cambia una sola vez
            let near = if world.house_of(ps.pos) == Some(g.house) { -1.0 } else { 1.0 };
            let foot = g.foot(near * 0.75);
            let lined = ps.pos.y < 1.0 && (foot.dist_flat(ps.pos) < 0.45 || self.lined && foot.dist_flat(ps.pos) < 1.2);
            self.lined = lined;
            if lined {
                // Delante del hueco: a través, y si está tapiado o es una ventana ya decide el servidor
                self.next = g.foot(-near);
                at_boards = true;
            } else if self.repath <= 0.0 {
                self.repath = 0.4;
                self.next = world.nav_target(ps.pos, foot);
            }
        } else if self.repath <= 0.0 || self.next.dist_flat(ps.pos) < 0.8 {
            self.repath = 0.4;
            self.next = world.nav_target(ps.pos, prey.pos);
        }
        let to = (self.next - ps.pos).flat();
        let face = if d < 6.0 && !at_boards { (prey.pos - ps.pos).flat() } else { to };
        if face.len() > 0.1 {
            // Tambaleo
            let wobble = (self.t * 1.7 + self.seq as f32 * 0.0).sin() * 0.15;
            self.turn_to(face.yaw() + wobble, -0.15, 5.0);
        }
        if to.len() > 0.2 && d > 0.9 {
            let m = to.norm();
            let f = V3::from_yaw(self.yaw);
            let r = V3::right_of_yaw(self.yaw);
            cmd.fwd = Cmd::axis(m.dot(f) * self.zombie_speed);
            cmd.strafe = Cmd::axis(m.dot(r) * self.zombie_speed);
            if self.zombie_sprint {
                cmd.buttons |= btn::SPRINT;
            }
        }
        // Atascado
        self.stuck_t += DT;
        if at_boards {
            self.stuck_t = 0.0;
        }
        if self.stuck_t > 1.2 {
            if ps.pos.dist_flat(self.stuck_from) < 0.4 && d > 1.5 {
                // Quizá le corte el paso una casa tapiada que solo tenía que cruzar
                self.gap = world.gap_near(ps.pos).filter(|&k| world.planks[k] > 0);
                cmd.buttons |= btn::JUMP;
                self.repath = 0.0;
            }
            self.stuck_t = 0.0;
            self.stuck_from = ps.pos;
        }
        cmd.yaw = self.yaw;
        cmd.pitch = self.pitch;
        cmd
    }

    /// Para entrar en una casa, o salir de ella, el zombi elige un hueco: el más a mano, con algo
    /// de azar para que no vayan todos al mismo, y mejor si no está tapiado.
    fn pick_gap(&mut self, world: &World, from: V3, to: V3) {
        let (a, b) = (world.house_of(from), world.house_of(to));
        if world.planks.is_empty() || a == b {
            // Un hueco cogido por ir a cruzar una casa se suelta en cuanto se abre
            self.gap = self.gap.filter(|&k| world.planks.get(k).is_some_and(|n| *n > 0) && world.gaps[k].foot(0.0).dist_flat(from) < 2.0);
            return;
        }
        // Primero se sale de la propia
        let house = a.or(b);
        if self.gap.is_some_and(|k| Some(world.gaps[k].house) == house) {
            return;
        }
        let mut best = (None, f32::MAX);
        for (k, g) in world.gaps.iter().enumerate().filter(|(_, g)| !g.sealed && Some(g.house) == house) {
            // Contando lo que quede luego: quien sale de una casa, que salga por el lado bueno
            let cost = g.foot(0.0).dist_flat(from) + g.foot(0.0).dist_flat(to) + world.planks[k] as f32 * 1.5 + self.rng.range(0.0, 7.0);
            if cost < best.1 {
                best = (Some(k), cost);
            }
        }
        self.gap = best.0;
        self.repath = 0.0;
        self.lined = false;
    }

    fn turn_to(&mut self, yaw: f32, pitch: f32, rate: f32) {
        let step = rate * DT;
        self.yaw = approach_angle(self.yaw, yaw, step);
        self.pitch = approach(self.pitch, pitch.clamp(-1.3, 1.3), step);
    }

    fn random_waypoint(&mut self, world: &World) -> V3 {
        if world.waypoints.is_empty() {
            return V3::ZERO;
        }
        world.waypoints[self.rng.index(world.waypoints.len())]
    }

    /// Punto libre cercano a `want`, alcanzable desde `from`.
    fn free_point(&mut self, world: &World, want: V3, from: V3) -> V3 {
        let lim = world.half - 2.0;
        let want = v3(want.x.clamp(-lim, lim), 0.0, want.z.clamp(-lim, lim));
        if world.body_free(want, 0.4, 1.8) && world.walk_clear(from, want) {
            return want;
        }
        world
            .waypoints
            .iter()
            .copied()
            .min_by(|a, b| a.dist_flat(want).partial_cmp(&b.dist_flat(want)).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(from)
    }

    /// Busca dónde cubrirse de `threat`: un punto cercano y alcanzable desde
    /// el que no se le vea agachado (y, a ser posible, sí de pie, para asomarse).
    fn find_cover(&mut self, world: &World, pos: V3, threat: V3) -> Option<V3> {
        let mut best: Option<(V3, f32)> = None;
        let mut cands: Vec<V3> = world.waypoints.iter().copied().filter(|w| w.dist_flat(pos) < 16.0).collect();
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU + self.rng.range(0.0, 0.4);
            let r = self.rng.range(2.0, 8.0);
            cands.push(pos + v3(a.cos() * r, 0.0, a.sin() * r));
        }
        for c in cands {
            let c = v3(c.x, 0.0, c.z);
            if !world.body_free(c, 0.4, 1.3) || !world.walk_clear(pos, c) {
                continue;
            }
            let low = c + V3::UP * CROUCH_EYE;
            if world.los(threat, low) {
                continue;
            }
            let high = c + V3::UP * STAND_EYE;
            let peek = world.los(threat, high);
            let score = c.dist_flat(pos) - if peek { 4.0 } else { 0.0 } + (c.dist_flat(threat) < 6.0) as i32 as f32 * 20.0;
            if best.map(|b| score < b.1).unwrap_or(true) {
                best = Some((c, score));
            }
        }
        best.map(|b| b.0)
    }

    /// Camino hacia `to` dando un rodeo por un flanco (según el papel del
    /// bot), para no ir todos por la calle principal.
    fn route(&mut self, world: &World, from: V3, to: V3) -> V3 {
        if self.via_done || self.role == 3 || from.dist_flat(to) < 30.0 {
            return to;
        }
        if self.via.is_none() {
            let side = if self.role % 2 == 0 { 1.0 } else { -1.0 };
            let dir = (to - from).flat().norm();
            let perp = dir.cross(V3::UP).norm() * side;
            let want = from.lerp(to, 0.55) + perp * self.rng.range(18.0, 30.0);
            let via = world.waypoints.iter().copied().filter(|w| w.dist_flat(to) < from.dist_flat(to)).min_by(|a, b| {
                a.dist_flat(want).partial_cmp(&b.dist_flat(want)).unwrap_or(std::cmp::Ordering::Equal)
            });
            self.via = via;
        }
        match self.via {
            Some(p) if p.dist_flat(from) > 4.0 => p,
            _ => {
                self.via_done = true;
                to
            }
        }
    }

    /// Como `route`, pero por fuera: por el centro van todos y no pasa nadie.
    fn by_the_edge(&mut self, world: &World, from: V3, to: V3) -> V3 {
        if !self.via_done && self.via.is_none() && from.dist_flat(to) > 50.0 {
            let dir = (to - from).flat().norm();
            let side = dir.cross(V3::UP).norm() * if self.rng.chance(0.5) { 1.0 } else { -1.0 };
            let lim = world.half - 6.0;
            let want = from.lerp(to, 0.5).flat() * 0.4 + side * self.rng.range(38.0, 60.0);
            let want = v3(want.x.clamp(-lim, lim), 0.0, want.z.clamp(-lim, lim));
            self.via = world.waypoints.iter().copied().min_by(|a, b| a.dist_flat(want).total_cmp(&b.dist_flat(want)));
        }
        self.via_done |= self.via.is_none_or(|p| p.dist_flat(from) < 6.0);
        if self.via_done { to } else { self.via.unwrap_or(to) }
    }

    fn wants_use(&self, my_team: u8, v: &BotView, ps: &PState) -> bool {
        if v.mode != Mode::Sd || v.phase != Phase::Playing {
            return false;
        }
        let near = |p: V3| p.dist_flat(ps.pos) < 1.8;
        if v.bomb_state == bomb_state::NONE && my_team == v.attackers {
            return v.bomb_sites.iter().any(|s| near(*s));
        }
        v.bomb_state == bomb_state::PLANTED && my_team != v.attackers && near(v.bomb_sites[v.bomb_site as usize % 2])
    }

    /// Empieza a seguir a `who` (o deja de hacerlo).
    pub fn obey(&mut self, who: Option<u8>) {
        self.follow = who;
        self.plan = Plan::Advance;
        self.think_t = 0.0;
    }

    /// Hacia dónde avanzar: con quien se lo ha pedido, con su escuadra o a su objetivo.
    fn advance(&mut self, me: u8, team: u8, v: &BotView, world: &World, ps: &PState) -> V3 {
        let boss = self.follow.and_then(|id| v.players.iter().find(|p| p.id == id && p.alive && p.team == team));
        if boss.is_none() {
            self.follow = None;
        }
        self.nail = None;
        if let Some(den) = v.den.filter(|_| boss.is_none()) {
            return self.hold(den, me, v, world, ps);
        }
        let carrying = v.players.iter().any(|p| p.id == me && p.carrying);
        if let Some(b) = boss.filter(|_| !carrying) {
            return beside(b, me, 2.8, world, ps);
        }
        let own = self.objective(me, team, v, world, ps);
        // Lejos del objetivo se avanza con la escuadra; al llegar, cada uno a lo suyo
        if carrying || own.dist_flat(ps.pos) < 20.0 || v.mode == Mode::Ctf && keeper(team, v) == Some(me) {
            return own;
        }
        let squad = squad(me, team, v);
        match squad.iter().find(|p| p.alive) {
            Some(l) if l.id != me => if l.pos.dist(ps.pos) < 60.0 { beside(l, me, 4.5, world, ps) } else { own },
            // Quien guía espera un poco a los que vienen detrás
            _ => {
                let late = squad.iter().any(|p| p.alive && (12.0..60.0).contains(&p.pos.dist(ps.pos)));
                if late && self.t > self.wait_after {
                    self.wait_until = self.t + 5.0;
                    self.wait_after = self.t + 20.0;
                }
                if late && self.t < self.wait_until && self.last_known.is_none() { ps.pos } else { own }
            }
        }
    }

    /// Zombis: defender la casa. Cada bot tiene su hueco: lo tapia, y luego lo vigila desde dentro.
    fn hold(&mut self, den: [f32; 4], me: u8, v: &BotView, world: &World, ps: &PState) -> V3 {
        let inside = |p: V3| p.x > den[0] && p.x < den[1] && p.z > den[2] && p.z < den[3];
        let gaps: Vec<usize> = (0..world.gaps.len()).filter(|&k| world.gaps[k].house == den && !world.gaps[k].sealed).collect();
        if gaps.is_empty() {
            return ps.pos;
        }
        // Con alguien del grupo fuera se deja una puerta libre: la que tenga más cerca
        let out = v.players.iter().find(|p| p.alive && !p.zombie && !inside(p.pos)).map(|p| p.pos);
        let door = out.and_then(|o| gaps.iter().copied().filter(|&k| world.gaps[k].door).min_by(|&a, &b| world.gaps[a].foot(0.0).dist(o).total_cmp(&world.gaps[b].foot(0.0).dist(o))));
        let rank = v.players.iter().filter(|p| p.bot && !p.zombie && p.id < me).count();
        let mine = gaps[rank % gaps.len()];
        let hurt = |k: &usize| world.planks[*k] < crate::world::PLANKS && Some(*k) != door && !v.players.iter().any(|p| p.zombie && p.alive && p.pos.dist_flat(world.gaps[*k].foot(0.0)) < 3.5);
        // En cada hueco, uno solo: dos se empujan y el que queda en el marco no deja clavar
        let taken = |k: &usize| {
            let far = |p: V3| world.gaps[*k].foot(0.0).dist_flat(p);
            v.players.iter().any(|p| p.bot && p.alive && !p.zombie && p.id != me && far(p.pos) < 2.0 && (far(p.pos), p.id) < (far(ps.pos), me))
        };
        let hurt = |k: &usize| hurt(k) && !taken(k);
        // Primero el suyo; luego, cualquiera que falte
        self.nail = Some(mine).filter(hurt).or_else(|| gaps.iter().copied().filter(hurt).min_by(|&a, &b| world.gaps[a].foot(0.0).dist(ps.pos).total_cmp(&world.gaps[b].foot(0.0).dist(ps.pos))));
        match self.nail {
            Some(k) => world.gaps[k].foot(-0.9),
            None => {
                let post = world.gaps[mine].foot(-2.4) + world.gaps[mine].out.cross(V3::UP) * (rank / gaps.len()) as f32;
                if self.target.is_none() && post.dist_flat(ps.pos) < 1.5 {
                    self.turn_to(world.gaps[mine].out.yaw() + (self.t * 0.7).sin() * 0.5, 0.0, 3.0);
                }
                self.free_point(world, post, ps.pos)
            }
        }
    }

    /// Hacia dónde ir según el modo de juego.
    fn objective(&mut self, me: u8, team: u8, v: &BotView, world: &World, ps: &PState) -> V3 {
        let enemy_near = |v: &BotView| {
            v.players
                .iter()
                .filter(|p| p.alive && p.id != me && (!v.teams || p.team != team))
                .min_by(|a, b| a.pos.dist(ps.pos).partial_cmp(&b.pos.dist(ps.pos)).unwrap_or(std::cmp::Ordering::Equal))
                .map(|p| p.pos)
        };
        let wander = |b: &mut Brain, world: &World| -> V3 {
            b.wander_t -= 0.3;
            if b.wander.map(|w| w.dist_flat(ps.pos) < 2.0).unwrap_or(true) || b.wander_t <= 0.0 {
                b.wander = Some(b.random_waypoint(world));
                b.wander_t = 40.0;
            }
            b.wander.unwrap()
        };
        if let Some((lk, age)) = self.last_known {
            if age < 6.0 && !matches!(v.mode, Mode::Sd | Mode::Ctf | Mode::Hq) {
                return lk;
            }
        }
        match v.mode {
            Mode::Ctf => {
                let mine = v.flags[team as usize % 2];
                let theirs = v.flags[1 - team as usize % 2];
                let carrying = theirs.state == flag_state::CARRIED && theirs.carrier == me;
                if carrying != self.had_flag {
                    // Otro viaje, otro camino
                    self.had_flag = carrying;
                    self.via = None;
                    self.via_done = false;
                }
                if carrying {
                    return self.by_the_edge(world, ps.pos, v.flag_bases[team as usize % 2]);
                }
                // Recuperar la nuestra si se la llevan; todos, si también tenemos la suya: sin la
                // nuestra en casa no hay punto
                if mine.state != flag_state::HOME && (self.role < 2 || keeper(team, v) == Some(me) || mine.state == flag_state::DROPPED || theirs.state == flag_state::CARRIED) {
                    return mine.pos;
                }
                if keeper(team, v) == Some(me) {
                    // Defensor: cerca de la base
                    let base = v.flag_bases[team as usize % 2];
                    return if ps.pos.dist_flat(base) > 10.0 { base } else { wander(self, world) };
                }
                if theirs.state == flag_state::CARRIED {
                    // Escoltar al compañero que la lleva
                    return v.players.iter().find(|p| p.id == theirs.carrier).map(|p| p.pos).unwrap_or(theirs.pos);
                }
                self.by_the_edge(world, ps.pos, theirs.pos)
            }
            Mode::Sd => {
                let site = v.bomb_sites[(if v.bomb_state == bomb_state::PLANTED { v.bomb_site as usize } else { (self.role % 2) as usize }) % 2];
                if team == v.attackers && v.bomb_state != bomb_state::PLANTED {
                    self.route(world, ps.pos, site)
                } else if v.bomb_state == bomb_state::PLANTED {
                    site
                } else if ps.pos.dist_flat(site) > 9.0 {
                    site
                } else {
                    // Defender: patrullar alrededor
                    let a = self.t * 0.2 + self.role as f32;
                    site + v3(a.cos() * 6.0, 0.0, a.sin() * 6.0)
                }
            }
            Mode::Hq if v.hq_state != hq_state::NONE => {
                if ps.pos.dist_flat(v.hq_pos) < 2.5 {
                    let a = self.t * 0.5 + self.role as f32 * 1.6;
                    v.hq_pos + v3(a.cos() * 1.8, 0.0, a.sin() * 1.8)
                } else {
                    v.hq_pos
                }
            }
            _ => {
                // Ir a por el enemigo más cercano la mitad de las veces; si no, patrullar
                if self.role % 2 == 0 {
                    enemy_near(v).unwrap_or_else(|| wander(self, world))
                } else {
                    wander(self, world)
                }
            }
        }
    }
}

/// Cuántos bots avanzan juntos.
const SQUAD: usize = 3;

/// A quien lleva la bandera o va a por ella solo lo para un enemigo a menos de estos metros.
const RUNNER_FIGHT: f32 = 22.0;

/// En «Captura la bandera», el bot que se queda guardando la suya. Con uno por equipo basta:
/// antes tocaba al azar y a veces se quedaba la escuadra entera.
fn keeper(team: u8, v: &BotView) -> Option<u8> {
    let mut mates = v.players.iter().filter(|p| p.team == team && !p.zombie);
    let last = mates.clone().filter(|p| p.bot).last()?;
    (mates.nth(2).is_some()).then_some(last.id)
}

/// La escuadra de `me`, él incluido. La guía el primero que siga en pie.
fn squad(me: u8, team: u8, v: &BotView) -> Vec<&PView> {
    let bots: Vec<&PView> = v.players.iter().filter(|p| v.teams && p.bot && !p.zombie && p.team == team && (p.id == me || v.mode != Mode::Ctf || keeper(team, v) != Some(p.id))).collect();
    let k = bots.iter().position(|p| p.id == me).unwrap_or(0);
    bots.chunks(SQUAD).nth(k / SQUAD).unwrap_or_default().to_vec()
}

/// Un sitio detrás de `l`, a un lado o al otro según `me`; si `l` se para cerca, donde esté.
fn beside(l: &PView, me: u8, gap: f32, world: &World, ps: &PState) -> V3 {
    if l.moving < 0.2 && l.pos.dist(ps.pos) < gap + 3.0 {
        return ps.pos;
    }
    let turn = std::f32::consts::PI + (me % 3) as f32 * 0.8 - 0.8;
    let want = l.pos + V3::from_yaw(l.yaw + turn) * gap;
    if world.body_free(want, 0.4, 1.8) && world.walk_clear(l.pos, want) { want } else { l.pos }
}

/// ¿Está la ametralladora `k` en su sitio y sin nadie vivo al lado, aparte de `me`?
fn gun_free(v: &BotView, world: &World, me: u8, k: u8) -> bool {
    world.turrets.get(k as usize).is_some_and(|t| !t.carried && !v.players.iter().any(|p| p.alive && p.id != me && (p.mounted == k || p.pos.dist(t.stand) < 1.5)))
}

fn angle_between(a: V3, b: V3) -> f32 {
    a.dot(b).clamp(-1.0, 1.0).acos()
}

/// Ángulos para lanzar una granada (velocidad 15 m/s en la mirada y 2,5
/// hacia arriba) de modo que caiga cerca de `to`.
pub fn throw_angles(from: V3, to: V3) -> (f32, f32) {
    let d = (to - from).flat().len();
    let h = to.y - from.y;
    let yaw = (to - from).yaw();
    let mut best = (0.3f32, f32::MAX);
    let mut p = -0.3f32;
    while p < 1.2 {
        let vx = 15.0 * p.cos();
        let vy = 15.0 * p.sin() + 2.5;
        // y(t) = vy t - g/2 t^2 = h  →  t positiva mayor
        let disc = vy * vy + 2.0 * GRAVITY * -h;
        if disc >= 0.0 {
            let t = (vy + disc.sqrt()) / GRAVITY;
            // La granada rueda algo tras caer
            let range = vx * t * 0.92;
            let e = (range - d).abs();
            if e < best.1 {
                best = (p, e);
            }
        }
        p += 0.02;
    }
    (yaw, best.0)
}
