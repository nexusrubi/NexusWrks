//! Game maker: Play mode with a walking player character, a follow camera, touch
//! controls, a HUD, and per-object *behaviours* (spawn points, coins, kill bricks,
//! jump pads, moving platforms, enemies, particle emitters, scripts...).
//!
//! Play (F5) runs the physics simulation as well, so unanchored parts can be pushed
//! around by players. In a Team Create session the host runs the game (physics,
//! behaviours and scripts) and every player moves their own character (see `net.rs`).

use crate::app::{App, RenderView};
use crate::fx::Emit;
use crate::physics::{named_enum, object_shape, Collider, Collision, ImpactFx, Sound};
use crate::scene::{Kind, Object};
use macroquad::prelude::*;
use crate::gfx::{hex, icon, lighten, round_rect, Icon};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

named_enum!(CamMode { Third => "Third Person", First => "First Person", Top => "Top Down", Scene => "Scene Camera" });

/// Game-wide settings (Properties → Game → Game Settings), saved with the file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GameSettings {
    pub title: String,
    pub camera: CamMode,
    /// Metres per second.
    pub walk_speed: f32,
    /// Metres.
    pub jump_height: f32,
    /// Multiplies the world gravity for players (games feel better with snappy jumps).
    pub player_gravity: f32,
    /// Players below this height respawn.
    pub respawn_height: f32,
    /// Seconds (0 = no limit).
    pub time_limit: f32,
    /// Score needed to win (0 = only Goal parts win).
    pub score_to_win: i32,
    pub start_message: String,
    pub win_message: String,
    pub show_names: bool,
    pub max_players: u32,
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            title: "My Game".into(),
            camera: CamMode::Third,
            walk_speed: 6.0,
            jump_height: 1.8,
            player_gravity: 2.2,
            respawn_height: -25.0,
            time_limit: 0.0,
            score_to_win: 0,
            start_message: String::new(),
            win_message: "You win!".into(),
            show_names: true,
            max_players: 8,
        }
    }
}

fn d_one() -> i32 {
    1
}
fn d_jump() -> f32 {
    16.0
}
fn d_boost() -> f32 {
    1.8
}
fn d_secs() -> f32 {
    3.0
}
fn d_spin() -> Vec3 {
    vec3(0.0, 0.0, 90.0)
}
fn d_bob_h() -> f32 {
    0.4
}
fn d_period() -> f32 {
    3.0
}
fn d_offset() -> Vec3 {
    vec3(0.0, 4.0, 0.0)
}
fn d_enemy_speed() -> f32 {
    3.0
}
fn d_range() -> f32 {
    12.0
}
fn d_size() -> f32 {
    0.5
}
fn d_rate() -> f32 {
    1.0
}

/// Something an object does in Play mode (like a Unity component).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Behavior {
    /// Players start here.
    Spawn,
    /// Touch to respawn here after falling or dying.
    Checkpoint,
    /// Touch to collect points (players walk through it).
    Coin {
        #[serde(default = "d_one")]
        points: i32,
    },
    /// Touch and you respawn.
    Kill,
    /// Touch to win.
    Goal,
    /// Launches players upwards (metres per second).
    JumpPad {
        #[serde(default = "d_jump")]
        power: f32,
    },
    /// Speeds players up for a while.
    SpeedPad {
        #[serde(default = "d_boost")]
        boost: f32,
        #[serde(default = "d_secs")]
        seconds: f32,
    },
    /// Sends players to another object.
    Teleport {
        #[serde(default)]
        target: String,
    },
    /// Turns continuously (degrees per second about X, Y, Z).
    Spin {
        #[serde(default = "d_spin")]
        speed: Vec3,
    },
    /// Floats up and down.
    Bob {
        #[serde(default = "d_bob_h")]
        height: f32,
        #[serde(default = "d_period")]
        period: f32,
    },
    /// Moves back and forth by `offset` (moving platform); players ride along.
    Mover {
        #[serde(default = "d_offset")]
        offset: Vec3,
        #[serde(default = "d_period")]
        period: f32,
    },
    /// Chases the nearest player within range; touching it kills.
    Enemy {
        #[serde(default = "d_enemy_speed")]
        speed: f32,
        #[serde(default = "d_range")]
        range: f32,
    },
    /// Continuous particles (campfire, fountain, snow...). Also shows in the editor.
    Emitter {
        #[serde(default)]
        effect: Emit,
        #[serde(default = "d_size")]
        size: f32,
        #[serde(default = "d_rate")]
        rate: f32,
    },
    /// Plays a sound when touched.
    TouchSound {
        #[serde(default)]
        sound: Sound,
    },
    /// Players and parts pass through it.
    Ghost,
    /// Floating text above the object.
    Label {
        #[serde(default)]
        text: String,
    },
    /// A Rhai script (see `script.rs` for the API).
    Script {
        #[serde(default)]
        code: String,
    },
}

impl Behavior {
    /// Every behaviour with default settings (the "Add Behaviour" list).
    pub fn defaults() -> Vec<Behavior> {
        vec![
            Behavior::Spawn,
            Behavior::Checkpoint,
            Behavior::Coin { points: 1 },
            Behavior::Kill,
            Behavior::Goal,
            Behavior::JumpPad { power: d_jump() },
            Behavior::SpeedPad { boost: d_boost(), seconds: d_secs() },
            Behavior::Teleport { target: String::new() },
            Behavior::Spin { speed: d_spin() },
            Behavior::Bob { height: d_bob_h(), period: d_period() },
            Behavior::Mover { offset: d_offset(), period: d_period() },
            Behavior::Enemy { speed: d_enemy_speed(), range: d_range() },
            Behavior::Emitter { effect: Emit::Campfire, size: d_size(), rate: d_rate() },
            Behavior::TouchSound { sound: Sound::Boing },
            Behavior::Ghost,
            Behavior::Label { text: "Hello!".into() },
            Behavior::Script { code: crate::script::TEMPLATES[0].1.to_string() },
        ]
    }

    pub fn key(&self) -> &'static str {
        match self {
            Behavior::Spawn => "spawn",
            Behavior::Checkpoint => "checkpoint",
            Behavior::Coin { .. } => "coin",
            Behavior::Kill => "kill",
            Behavior::Goal => "goal",
            Behavior::JumpPad { .. } => "jump_pad",
            Behavior::SpeedPad { .. } => "speed_pad",
            Behavior::Teleport { .. } => "teleport",
            Behavior::Spin { .. } => "spin",
            Behavior::Bob { .. } => "bob",
            Behavior::Mover { .. } => "mover",
            Behavior::Enemy { .. } => "enemy",
            Behavior::Emitter { .. } => "emitter",
            Behavior::TouchSound { .. } => "touch_sound",
            Behavior::Ghost => "ghost",
            Behavior::Label { .. } => "label",
            Behavior::Script { .. } => "script",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Behavior::Spawn => "Spawn Point",
            Behavior::Checkpoint => "Checkpoint",
            Behavior::Coin { .. } => "Coin",
            Behavior::Kill => "Kill Brick",
            Behavior::Goal => "Goal",
            Behavior::JumpPad { .. } => "Jump Pad",
            Behavior::SpeedPad { .. } => "Speed Pad",
            Behavior::Teleport { .. } => "Teleporter",
            Behavior::Spin { .. } => "Spin",
            Behavior::Bob { .. } => "Float",
            Behavior::Mover { .. } => "Moving Platform",
            Behavior::Enemy { .. } => "Enemy",
            Behavior::Emitter { .. } => "Particle Emitter",
            Behavior::TouchSound { .. } => "Touch Sound",
            Behavior::Ghost => "No Collision",
            Behavior::Label { .. } => "Label",
            Behavior::Script { .. } => "Script",
        }
    }

    pub fn from_key(k: &str) -> Option<Behavior> {
        let k = k.to_ascii_lowercase().replace([' ', '-'], "_");
        let alias = match k.as_str() {
            "spawn_point" | "start" => "spawn",
            "kill_brick" | "lava" | "killbrick" => "kill",
            "win" | "finish" | "goal_zone" => "goal",
            "jumppad" | "trampoline" => "jump_pad",
            "speedpad" | "boost" => "speed_pad",
            "teleporter" | "portal" => "teleport",
            "float" | "hover" => "bob",
            "moving_platform" | "platform" | "move" => "mover",
            "particles" | "particle_emitter" | "vfx" => "emitter",
            "sound" => "touch_sound",
            "no_collision" | "noclip" | "cancollide_off" => "ghost",
            "text" | "sign" => "label",
            "lua" | "code" => "script",
            "collectible" | "pickup" => "coin",
            other => other,
        };
        Behavior::defaults().into_iter().find(|b| b.key() == alias)
    }

    pub fn keys() -> String {
        Behavior::defaults().iter().map(|b| b.key()).collect::<Vec<_>>().join(", ")
    }

    /// Players walk through it.
    pub fn passable(&self) -> bool {
        matches!(self, Behavior::Coin { .. } | Behavior::Ghost | Behavior::Teleport { .. })
    }

    /// Moves the object every frame.
    pub fn animates(&self) -> bool {
        matches!(self, Behavior::Spin { .. } | Behavior::Bob { .. } | Behavior::Mover { .. } | Behavior::Enemy { .. })
    }
}

/// True if any of the object's behaviours lets things pass through it.
pub fn passable(o: &Object) -> bool {
    o.behaviors.iter().any(|b| b.passable())
}

// ------------------------------------------------------------------ runtime

pub const RADIUS: f32 = 0.35;
pub const HEIGHT: f32 = 1.8;

#[derive(Clone, Debug)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub color: Color,
    /// Feet position.
    pub pos: Vec3,
    pub vel: Vec3,
    /// Facing (radians, 0 = +X).
    pub yaw: f32,
    pub grounded: bool,
    pub score: i32,
    pub spawn: Vec3,
    pub dead: f32,
    pub boost: f32,
    pub boost_t: f32,
    pub won: bool,
    /// Walk-cycle phase (radians) and speed (for the legs).
    pub walk: f32,
    pub walk_amt: f32,
    /// Controlled on this device (else a network player).
    pub local: bool,
    /// Network players: where we are easing towards.
    pub target: Vec3,
    pub target_yaw: f32,
    pub ground: Option<u64>,
    pub touching: HashSet<u64>,
    pub checkpoints: HashSet<u64>,
    coyote: f32,
    jump_buf: f32,
}

impl Player {
    pub fn new(id: u32, name: String, color: Color, at: Vec3, local: bool) -> Self {
        Player {
            id,
            name,
            color,
            pos: at,
            vel: Vec3::ZERO,
            yaw: 0.0,
            grounded: false,
            score: 0,
            spawn: at,
            dead: 0.0,
            boost: 1.0,
            boost_t: 0.0,
            won: false,
            walk: 0.0,
            walk_amt: 0.0,
            local,
            target: at,
            target_yaw: 0.0,
            ground: None,
            touching: HashSet::new(),
            checkpoints: HashSet::new(),
            coyote: 0.0,
            jump_buf: 0.0,
        }
    }

    /// Centres of the three spheres that make up the capsule.
    fn spheres(&self) -> [Vec3; 3] {
        [self.pos + Vec3::Z * RADIUS, self.pos + Vec3::Z * (HEIGHT * 0.5), self.pos + Vec3::Z * (HEIGHT - RADIUS)]
    }

    pub fn head(&self) -> Vec3 {
        self.pos + Vec3::Z * (HEIGHT - 0.2)
    }
}

/// A game sound or effect that network clients should also see/hear.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "e", rename_all = "snake_case")]
pub enum GameEvent {
    Sound { s: Sound, at: Vec3 },
    Fx { k: ImpactFx, at: Vec3 },
    Banner { text: String, secs: f32 },
    Over { text: String },
}

pub struct GameRun {
    pub players: Vec<Player>,
    pub time: f32,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_dist: f32,
    pub banner: Option<(String, f32)>,
    pub over: Option<String>,
    /// Network client: the host runs behaviours, scripts and physics.
    pub client: bool,
    /// Starting transforms of animated objects.
    pub base: HashMap<u64, (Vec3, Vec3)>,
    /// Object matrices last frame (to carry players on moving platforms).
    pub prev_m: HashMap<u64, Mat4>,
    pub enemy_pos: HashMap<u64, Vec3>,
    /// Objects created by scripts (removed when the game stops).
    pub spawned: Vec<u64>,
    pub scripts: Option<crate::script::Scripts>,
    pub log: Vec<String>,
    /// Outgoing to network clients.
    pub events: Vec<GameEvent>,
    /// Client: triggers touched (sent to the host).
    pub touch_out: Vec<u64>,
    // Input
    joy: Option<(u64, Vec2, Vec2)>,
    look: Option<(u64, Vec2)>,
    jump_touch: Option<u64>,
    mouse_look: bool,
    /// Automated input (MCP): move (x right, y forward), jump.
    pub auto_input: Option<(Vec2, bool)>,
    pub win_t: f32,
}

impl GameRun {
    /// Lets go of the stick, look and jump fingers (after the app was away).
    pub fn drop_touches(&mut self) {
        self.joy = None;
        self.look = None;
        self.jump_touch = None;
    }

    pub fn local(&self) -> Option<&Player> {
        self.players.iter().find(|p| p.local)
    }
    pub fn local_mut(&mut self) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.local)
    }
    pub fn banner(&mut self, text: impl Into<String>, secs: f32) {
        let text = text.into();
        if !self.client {
            self.events.push(GameEvent::Banner { text: text.clone(), secs });
        }
        self.banner = Some((text, secs));
    }
    pub fn log(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
        if self.log.len() > 60 {
            self.log.remove(0);
        }
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rot_deg(r: Vec3) -> Quat {
    let r = r * (std::f32::consts::PI / 180.0);
    Quat::from_euler(EulerRot::ZYX, r.z, r.y, r.x)
}

fn to_euler_deg(q: Quat) -> Vec3 {
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    vec3(x, y, z) * (180.0 / std::f32::consts::PI)
}

/// Top surface point of an object (for spawning players on it).
fn top_of(o: &Object) -> Vec3 {
    match object_shape(o, Collision::Auto) {
        Some(c) => {
            let ext = match c.shape {
                crate::physics::Shape::Sphere(r) => r,
                crate::physics::Shape::Box(h) => (c.axes.x_axis * h.x).z.abs() + (c.axes.y_axis * h.y).z.abs() + (c.axes.z_axis * h.z).z.abs(),
            };
            c.center + Vec3::Z * ext
        }
        None => o.pos,
    }
}

impl App {
    pub fn game_running(&self) -> bool {
        self.game.is_some()
    }

    /// F5 / Play: start or stop the game.
    pub fn game_toggle(&mut self) {
        if self.game.is_some() {
            self.game_stop(true);
        } else {
            self.game_start(false);
        }
    }

    /// Starts Play mode (`client`: joined a networked game run by the host).
    pub fn game_start(&mut self, client: bool) {
        if self.game.is_some() {
            return;
        }
        self.phys_stop_quiet();
        self.phys_start_quiet();
        self.menu = None;
        let settings = self.game_settings.clone();
        let spawn = self.spawn_point();
        let mut base = HashMap::new();
        for o in &self.scene.objects {
            if o.behaviors.iter().any(|b| b.animates()) || o.behaviors.iter().any(|b| matches!(b, Behavior::Coin { .. })) {
                base.insert(o.uid, (o.pos, o.rot));
            }
        }
        let (name, color, id) = self.my_identity();
        // Spread players out a little so they don't spawn inside each other.
        let spawn = spawn + vec3(0.0, ((id % 3) as f32 - 1.0) * 0.8, 0.0);
        let mut me = Player::new(id, name, color, spawn, true);
        me.yaw = self.view.yaw.to_radians() + std::f32::consts::PI;
        // Start behind the player, looking where they look.
        let cam_yaw = me.yaw - std::f32::consts::PI;
        let mut g = GameRun {
            players: vec![me],
            time: 0.0,
            cam_yaw,
            cam_pitch: 18.0,
            cam_dist: if settings.camera == CamMode::Top { 14.0 } else { 7.0 },
            banner: None,
            over: None,
            client,
            base,
            prev_m: HashMap::new(),
            enemy_pos: HashMap::new(),
            spawned: Vec::new(),
            scripts: None,
            log: Vec::new(),
            events: Vec::new(),
            touch_out: Vec::new(),
            joy: None,
            look: None,
            jump_touch: None,
            mouse_look: false,
            auto_input: None,
            win_t: 0.0,
        };
        if !settings.start_message.is_empty() {
            g.banner(settings.start_message.clone(), 3.0);
        } else {
            let hint = if self.mobile { "Left stick to move, tap Jump" } else { "WASD to move, Space to jump, drag to look - Esc stops" };
            g.banner = Some((format!("{}\n{hint}", settings.title), 3.0));
        }
        if !client {
            let (scripts, errs) = crate::script::Scripts::compile(&self.scene.objects);
            for e in errs {
                g.log(e);
            }
            g.scripts = Some(scripts);
        }
        self.game = Some(g);
        if !client {
            self.scripts_event(crate::script::ScriptEv::Start);
        }
        self.net_game_started();
    }

    /// Stops Play mode and puts everything back.
    pub fn game_stop(&mut self, broadcast: bool) {
        let Some(g) = self.game.take() else { return };
        // Objects made by scripts go away.
        if !g.spawned.is_empty() {
            self.scene.objects.retain(|o| !g.spawned.contains(&o.uid));
            self.scene.active = None;
        }
        self.phys_stop_quiet();
        if broadcast {
            self.net_game_stopped();
        }
        self.toast(if self.mobile { "Stopped" } else { "Game stopped - everything is back where it started" });
    }

    /// Name, colour and network id for the local player.
    pub fn my_identity(&self) -> (String, Color, u32) {
        let name = self.player_name_or_default();
        match &self.net {
            Some(n) => (name, n.my_color(), n.my_id),
            None => (name, crate::net::peer_color(1), 1),
        }
    }

    /// Where players start: a Spawn object's top, else the ground at the origin.
    pub fn spawn_point(&self) -> Vec3 {
        let spawns: Vec<&Object> = self.scene.objects.iter().filter(|o| o.visible && o.behaviors.contains(&Behavior::Spawn)).collect();
        if !spawns.is_empty() {
            let i = (self.game.as_ref().map_or(0, |g| g.players.len())) % spawns.len();
            return top_of(spawns[i]) + Vec3::Z * 0.05;
        }
        // Highest surface under the origin.
        let cols = self.game_colliders();
        let ro = vec3(0.0, 0.0, 60.0);
        let t = cols.iter().filter_map(|(_, c)| c.ray(ro, -Vec3::Z, 120.0)).fold(f32::MAX, f32::min);
        if t < 120.0 {
            ro - Vec3::Z * (t - 0.05)
        } else {
            vec3(0.0, 0.0, 0.05)
        }
    }

    /// Solid shapes players collide with: (object uid, collider, is a physics body).
    pub fn game_colliders(&self) -> Vec<(u64, Collider)> {
        let bodies: HashSet<u64> = self.phys.as_ref().map(|s| s.bodies.iter().map(|b| b.uid).collect()).unwrap_or_default();
        let mut out: Vec<(u64, Collider)> = self
            .scene
            .objects
            .iter()
            .filter(|o| o.visible && o.kind.is_mesh() && o.mesh.is_some() && !bodies.contains(&o.uid) && !passable(o))
            .filter_map(|o| {
                let coll = o.physics.as_ref().map_or(Collision::Auto, |p| p.collision);
                object_shape(o, coll).map(|c| (o.uid, c))
            })
            .collect();
        if let Some(sim) = &self.phys {
            out.extend(sim.bodies.iter().map(|b| (b.uid, b.collider())));
        }
        out
    }

    /// One frame of Play mode (input, behaviours, physics, players, scripts, camera).
    pub fn game_frame(&mut self, dt: f32) {
        let Some(mut g) = self.game.take() else { return };
        let dt = dt.clamp(0.0, 0.1);
        let running = g.over.is_none();
        if running {
            g.time += dt;
        } else {
            g.win_t += dt;
        }
        self.game_input(&mut g, dt);
        // Behaviours that move objects (host only; clients get positions from the host).
        if !g.client && running {
            self.game_animate(&mut g, dt);
        }
        self.game = Some(g);
        // Physics (host or offline).
        if self.game.as_ref().map_or(false, |g| !g.client) && running {
            self.phys_frame(dt);
        } else {
            self.fx_update(dt);
        }
        let mut g = self.game.take().unwrap();
        let cols = self.game_colliders();
        for i in 0..g.players.len() {
            if g.players[i].local {
                self.game_move_player(&mut g, i, &cols, dt);
            } else {
                let p = &mut g.players[i];
                let k = 1.0 - (-dt * 12.0).exp();
                let before = p.pos;
                p.pos = p.pos.lerp(p.target, k);
                if p.pos.distance(p.target) > 6.0 {
                    p.pos = p.target;
                }
                let mut dy = p.target_yaw - p.yaw;
                dy = (dy + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                p.yaw += dy * k;
                let sp = (p.pos - before).truncate().length() / dt.max(1e-3);
                p.walk_amt = p.walk_amt + ((sp / 6.0).min(1.0) - p.walk_amt) * k;
                p.walk += sp * dt * 2.2;
            }
        }
        if running {
            self.game_triggers(&mut g, &cols);
            if !g.client {
                self.game_rules(&mut g);
            }
        }
        // Remember matrices for platform riding next frame.
        g.prev_m.clear();
        for o in &self.scene.objects {
            if o.behaviors.iter().any(|b| b.animates()) || self.phys.as_ref().map_or(false, |s| s.bodies.iter().any(|b| b.uid == o.uid)) {
                g.prev_m.insert(o.uid, o.matrix());
            }
        }
        if let Some((_, t)) = &mut g.banner {
            *t -= dt;
            if *t <= 0.0 {
                g.banner = None;
            }
        }
        self.game = Some(g);
        if running && self.game.as_ref().map_or(false, |g| !g.client) {
            for (uid, player) in std::mem::take(&mut self.pending_touch) {
                self.scripts_event(crate::script::ScriptEv::Touched { uid, player });
            }
            self.scripts_event(crate::script::ScriptEv::Update(dt));
        }
        self.game_emitters();
    }

    /// Particle emitters run in the editor too (like Unity's scene view).
    pub fn game_emitters(&mut self) {
        if !self.phys_world.vfx {
            return;
        }
        let em: Vec<(Emit, Vec3, f32, f32)> = self
            .scene
            .objects
            .iter()
            .filter(|o| o.visible)
            .flat_map(|o| {
                let m = o.matrix();
                o.behaviors.iter().filter_map(move |b| match b {
                    Behavior::Emitter { effect, size, rate } => Some((*effect, m.transform_point3(Vec3::ZERO), *size, *rate)),
                    _ => None,
                })
            })
            .collect();
        for (e, p, s, r) in em {
            self.fx.emit(e, p, s, r);
        }
    }

    fn game_animate(&mut self, g: &mut GameRun, dt: f32) {
        let t = g.time;
        let players: Vec<Vec3> = g.players.iter().filter(|p| p.dead <= 0.0).map(|p| p.pos).collect();
        for o in &mut self.scene.objects {
            if o.behaviors.is_empty() || !o.visible {
                continue;
            }
            let Some(&(p0, r0)) = g.base.get(&o.uid) else { continue };
            let mut pos = p0;
            let mut rot = rot_deg(r0);
            let mut moved = false;
            for b in &o.behaviors {
                match b {
                    Behavior::Spin { speed } => {
                        rot = rot_deg(*speed * t) * rot;
                        moved = true;
                    }
                    Behavior::Coin { .. } if !o.behaviors.iter().any(|b| matches!(b, Behavior::Spin { .. })) => {
                        rot = Quat::from_rotation_z(t * 2.5) * rot;
                        pos.z += (t * 3.0).sin() * 0.08;
                        moved = true;
                    }
                    Behavior::Bob { height, period } => {
                        pos.z += (t / period.max(0.1) * std::f32::consts::TAU).sin() * height;
                        moved = true;
                    }
                    Behavior::Mover { offset, period } => {
                        let ph = (t / period.max(0.1)).rem_euclid(2.0);
                        let k = smoothstep(if ph < 1.0 { ph } else { 2.0 - ph });
                        pos += *offset * k;
                        moved = true;
                    }
                    Behavior::Enemy { speed, range } => {
                        let cur = *g.enemy_pos.entry(o.uid).or_insert(p0);
                        let target = players.iter().filter(|p| p.distance(cur) < *range).min_by(|a, b| a.distance(cur).partial_cmp(&b.distance(cur)).unwrap());
                        let goal = target.copied().unwrap_or(p0);
                        let mut d = (goal - cur).truncate();
                        let l = d.length();
                        let mut np = cur;
                        if l > 0.05 {
                            d /= l;
                            np += d.extend(0.0) * (speed * dt).min(l);
                            rot = Quat::from_rotation_z(d.y.atan2(d.x)) * rot;
                        }
                        g.enemy_pos.insert(o.uid, np);
                        pos = np + (pos - p0) + Vec3::Z * ((t * 8.0).sin().abs() * 0.08);
                        moved = true;
                    }
                    _ => {}
                }
            }
            if moved {
                o.pos = pos;
                o.rot = to_euler_deg(rot);
            }
        }
    }

    fn game_input(&mut self, g: &mut GameRun, dt: f32) {
        let s = self.s();
        let (sw, sh) = (screen_width(), screen_height());
        let mut mv = Vec2::ZERO;
        let mut jump = false;
        let mut look = Vec2::ZERO;
        let typing = self.modal != crate::app::Modal::None;
        if !typing {
            if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
                mv.y += 1.0;
            }
            if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
                mv.y -= 1.0;
            }
            if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
                mv.x += 1.0;
            }
            if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
                mv.x -= 1.0;
            }
            jump |= is_key_pressed(KeyCode::Space);
            if is_key_down(KeyCode::Q) {
                look.x -= 180.0 * dt;
            }
            if is_key_down(KeyCode::E) {
                look.x += 180.0 * dt;
            }
        }
        // Touch: left stick, jump button, drag elsewhere to look.
        let ts = crate::app::live_touches();
        // A finger the system dropped (e.g. lifted while the app was away) lets go of the stick.
        let has = |id: u64| ts.iter().any(|t| t.id == id);
        if g.joy.is_some_and(|j| !has(j.0)) {
            g.joy = None;
        }
        if g.look.is_some_and(|l| !has(l.0)) {
            g.look = None;
        }
        if g.jump_touch.is_some_and(|j| !has(j)) {
            g.jump_touch = None;
        }
        let jb = self.jump_button();
        if !ts.is_empty() {
            for t in &ts {
                let ended = matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                match t.phase {
                    TouchPhase::Started => {
                        if self.over_game_ui(t.position) {
                            continue;
                        }
                        if jb.0.distance(t.position) < jb.1 * 1.25 {
                            g.jump_touch = Some(t.id);
                            jump = true;
                        } else if t.position.x < sw * 0.45 && t.position.y > sh * 0.35 && g.joy.is_none() {
                            g.joy = Some((t.id, t.position, t.position));
                        } else if g.look.is_none() {
                            g.look = Some((t.id, t.position));
                        }
                    }
                    _ => {
                        if let Some((id, o, _)) = g.joy {
                            if id == t.id {
                                // Floating stick: the base follows the thumb when it goes past the rim.
                                let r = 60.0 * s;
                                let d = t.position - o;
                                let o = if d.length() > r * 1.3 { t.position - d.normalize() * r * 1.3 } else { o };
                                g.joy = if ended { None } else { Some((id, o, t.position)) };
                            }
                        }
                        if let Some((id, last)) = g.look {
                            if id == t.id {
                                look += (t.position - last) * 0.35;
                                g.look = if ended { None } else { Some((id, t.position)) };
                            }
                        }
                        if g.jump_touch == Some(t.id) && ended {
                            g.jump_touch = None;
                        }
                    }
                }
            }
            if !ts.iter().any(|t| Some(t.id) == g.joy.map(|j| j.0)) {
                g.joy = None;
            }
            if !ts.iter().any(|t| Some(t.id) == g.look.map(|j| j.0)) {
                g.look = None;
            }
        } else {
            g.joy = None;
            g.look = None;
            g.jump_touch = None;
            // Mouse: drag to look (outside the HUD buttons).
            if self.ptr.pressed && !self.over_game_ui(self.ptr.pos) {
                g.mouse_look = true;
            }
            if !self.ptr.down {
                g.mouse_look = false;
            }
            if g.mouse_look {
                look += self.ptr.delta * 0.35;
            }
            if self.ptr.wheel != 0.0 {
                g.cam_dist = (g.cam_dist * (-self.ptr.wheel * 0.12).exp()).clamp(2.0, 40.0);
            }
        }
        let mut stick_sprint = false;
        if let Some((_, o, c)) = g.joy {
            let r = 60.0 * s;
            let v = (c - o) / r;
            let len = v.length();
            // Dead zone, then a smooth ramp; pushed past the rim = sprint.
            let mag = ((len - 0.12) / 0.88).clamp(0.0, 1.0);
            stick_sprint = len > 1.2;
            mv = if len > 1e-4 { vec2(v.x, -v.y) / len * mag.powf(1.3) } else { Vec2::ZERO };
            // The camera swings round behind a moving player (not when steering straight back).
            if mv.length() > 0.3 && mv.y > -0.5 && g.look.is_none() && self.game_settings.camera != CamMode::First {
                look.x += mv.x * 70.0 * dt;
            }
        }
        if let Some((m, j)) = g.auto_input {
            mv = m;
            jump |= j;
        }
        // Camera.
        g.cam_yaw -= look.x.to_radians();
        g.cam_pitch = (g.cam_pitch + look.y).clamp(-75.0, 80.0);
        let first = self.game_settings.camera == CamMode::First;
        let run = (is_key_down(KeyCode::LeftShift) && !typing) || stick_sprint;
        let cam_yaw = g.cam_yaw;
        let Some(p) = g.local_mut() else { return };
        if p.dead > 0.0 || p.won {
            return;
        }
        // The camera sits at +dir(cam_yaw) and looks the other way: that's forward.
        let fwd = vec2(-cam_yaw.cos(), -cam_yaw.sin());
        let right = vec2(fwd.y, -fwd.x);
        let mut dir = fwd * mv.y + right * mv.x;
        if dir.length() > 1.0 {
            dir = dir.normalize();
        }
        let speed = self.game_settings.walk_speed * p.boost * if run { 1.6 } else { 1.0 };
        let want = dir * speed;
        let accel = if p.grounded { 45.0 } else { 14.0 };
        let cur = p.vel.truncate();
        let dv = want - cur;
        let step = accel * dt;
        let nv = if dv.length() <= step { want } else { cur + dv.normalize() * step };
        p.vel.x = nv.x;
        p.vel.y = nv.y;
        if first {
            p.yaw = cam_yaw + std::f32::consts::PI;
        } else if dir.length() > 0.1 {
            let target = dir.y.atan2(dir.x);
            let mut d = target - p.yaw;
            d = (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            p.yaw += d * (1.0 - (-dt * 14.0).exp());
        }
        if jump {
            p.jump_buf = 0.15;
        }
    }

    fn game_move_player(&mut self, g: &mut GameRun, i: usize, cols: &[(u64, Collider)], dt: f32) {
        let gravity = self.phys_world.gravity * self.game_settings.player_gravity.max(0.1);
        let jump_v = (2.0 * gravity * self.game_settings.jump_height.max(0.1)).sqrt();
        let floor = self.phys_world.floor;
        let respawn_z = self.game_settings.respawn_height;
        let prev_m = g.prev_m.clone();
        let p = &mut g.players[i];
        if p.dead > 0.0 {
            p.dead -= dt;
            if p.dead <= 0.0 {
                p.pos = p.spawn;
                p.vel = Vec3::ZERO;
                p.dead = 0.0;
            }
            return;
        }
        if p.won {
            p.vel.x *= 0.8;
            p.vel.y *= 0.8;
        }
        // Ride moving platforms: apply the platform's motion since last frame.
        if let Some(gu) = p.ground {
            if let (Some(m0), Some(o)) = (prev_m.get(&gu), self.scene.objects.iter().find(|o| o.uid == gu)) {
                let m1 = o.matrix();
                let np = m1.transform_point3(m0.inverse().transform_point3(p.pos));
                let d = np - p.pos;
                if d.length() < 2.0 {
                    p.pos = np;
                    // Turn with spinning platforms.
                    let f0 = m0.transform_vector3(Vec3::X).truncate();
                    let f1 = m1.transform_vector3(Vec3::X).truncate();
                    if f0.length() > 1e-4 && f1.length() > 1e-4 {
                        p.yaw += f1.y.atan2(f1.x) - f0.y.atan2(f0.x);
                    }
                }
            }
        }
        p.boost_t -= dt;
        if p.boost_t <= 0.0 {
            p.boost = 1.0;
        }
        p.coyote = if p.grounded { 0.12 } else { p.coyote - dt };
        p.jump_buf -= dt;
        if p.jump_buf > 0.0 && p.coyote > 0.0 {
            p.vel.z = jump_v;
            p.jump_buf = 0.0;
            p.coyote = 0.0;
            p.grounded = false;
        }
        p.vel.z -= gravity * dt;
        p.vel.z = p.vel.z.max(-60.0);
        let travel = p.vel * dt;
        let steps = ((travel.length() / 0.15).ceil() as usize).clamp(1, 8);
        let was_grounded = p.grounded;
        p.grounded = false;
        p.ground = None;
        let mut pushes: Vec<(u64, Vec3)> = Vec::new();
        let bodies: HashSet<u64> = self.phys.as_ref().map(|s| s.bodies.iter().map(|b| b.uid).collect()).unwrap_or_default();
        for _ in 0..steps {
            p.pos += travel / steps as f32;
            for _iter in 0..3 {
                let mut any = false;
                for (k, c) in p.spheres().into_iter().enumerate() {
                    for (uid, col) in cols {
                        if let Some((n, d)) = col.sphere_push(c, RADIUS) {
                            if bodies.contains(uid) {
                                // Push the part, and get pushed a little.
                                pushes.push((*uid, -n * d));
                                p.pos += n * d * 0.35;
                            } else {
                                // Step up small ledges instead of stopping.
                                if k == 0 && n.z.abs() < 0.3 && was_grounded {
                                    let probe = p.pos + (-n).truncate().normalize_or_zero().extend(0.0) * (RADIUS + 0.05) + Vec3::Z * 0.5;
                                    if let Some(t) = col.ray(probe, -Vec3::Z, 0.5) {
                                        let rise = 0.5 - t;
                                        if rise > 0.01 && rise < 0.45 {
                                            p.pos.z += rise + 0.01;
                                            any = true;
                                            continue;
                                        }
                                    }
                                }
                                p.pos += n * d;
                            }
                            any = true;
                            if n.z > 0.55 {
                                p.grounded = true;
                                p.ground = Some(*uid);
                                if p.vel.z < 0.0 {
                                    p.vel.z = 0.0;
                                }
                            } else if n.z < -0.5 {
                                if p.vel.z > 0.0 {
                                    p.vel.z = 0.0;
                                }
                            } else {
                                let into = p.vel.dot(n);
                                if into < 0.0 {
                                    p.vel -= n * into;
                                }
                            }
                        }
                    }
                }
                if floor && p.pos.z < 0.0 {
                    p.pos.z = 0.0;
                    p.grounded = true;
                    if p.vel.z < 0.0 {
                        p.vel.z = 0.0;
                    }
                    any = true;
                }
                if !any {
                    break;
                }
            }
        }
        // Stick to the ground when walking down slopes.
        if was_grounded && !p.grounded && p.vel.z <= 0.0 {
            let c = p.pos + Vec3::Z * RADIUS;
            for (uid, col) in cols {
                if let Some((n, _)) = col.sphere_push(c - Vec3::Z * 0.2, RADIUS) {
                    if n.z > 0.55 && !bodies.contains(uid) {
                        if let Some(t) = col.ray(p.pos + Vec3::Z * 0.3, -Vec3::Z, 0.6) {
                            p.pos.z += 0.3 - t;
                            p.grounded = true;
                            p.ground = Some(*uid);
                        }
                    }
                }
            }
        }
        let hs = p.vel.truncate().length();
        p.walk_amt += ((if p.grounded { (hs / 6.0).min(1.0) } else { 0.3 }) - p.walk_amt) * (1.0 - (-dt * 10.0).exp());
        p.walk += hs * dt * 2.2;
        let fell = p.pos.z < respawn_z;
        let id = p.id;
        if fell {
            self.game_kill(g, id, false);
        }
        if let Some(sim) = self.phys.as_mut() {
            for (uid, push) in pushes {
                if let Some(b) = sim.bodies.iter_mut().find(|b| b.uid == uid) {
                    let k = 6.0 / b.mass().max(0.2);
                    for v in &mut b.v {
                        *v += push * k;
                    }
                }
            }
        }
    }

    /// Kills a player (respawn after a moment). `effect`: show a burst.
    pub fn game_kill(&mut self, g: &mut GameRun, id: u32, effect: bool) {
        let Some(p) = g.players.iter_mut().find(|p| p.id == id) else { return };
        if p.dead > 0.0 || p.won {
            return;
        }
        let at = p.pos + Vec3::Z;
        if !p.local {
            return;
        }
        p.dead = if effect { 1.2 } else { 0.01 };
        p.vel = Vec3::ZERO;
        if effect {
            self.game_fx(g, ImpactFx::Poof, at);
            self.game_sound(g, Sound::Splat, at);
        }
    }

    pub fn game_sound(&mut self, g: &mut GameRun, s: Sound, at: Vec3) {
        if !g.client {
            g.events.push(GameEvent::Sound { s, at });
        }
        if self.phys_world.sound {
            self.play_sound(s, 0.9);
        }
    }

    pub fn game_fx(&mut self, g: &mut GameRun, k: ImpactFx, at: Vec3) {
        if !g.client {
            g.events.push(GameEvent::Fx { k, at });
        }
        if self.phys_world.vfx {
            if k == ImpactFx::Explosion {
                self.fx.explosion(at, 1.0);
            } else {
                self.fx.impact(k, at, Vec3::Z, 6.0);
            }
        }
    }

    /// Touch triggers for the local player (and, on the host, for network players' reports).
    fn game_triggers(&mut self, g: &mut GameRun, _cols: &[(u64, Collider)]) {
        let shapes: Vec<(u64, Collider, Vec<Behavior>)> = self
            .scene
            .objects
            .iter()
            .filter(|o| o.visible && !o.behaviors.is_empty() && o.kind.is_mesh())
            .filter(|o| o.behaviors.iter().any(|b| !matches!(b, Behavior::Spin { .. } | Behavior::Bob { .. } | Behavior::Emitter { .. } | Behavior::Label { .. } | Behavior::Ghost | Behavior::Mover { .. })))
            .filter_map(|o| object_shape(o, o.physics.as_ref().map_or(Collision::Auto, |p| p.collision)).map(|c| (o.uid, c, o.behaviors.clone())))
            .collect();
        let locals: Vec<usize> = (0..g.players.len()).filter(|&i| g.players[i].local && g.players[i].dead <= 0.0).collect();
        for i in locals {
            let spheres = g.players[i].spheres();
            let mut now = HashSet::new();
            for (uid, col, _) in &shapes {
                if spheres.iter().any(|c| col.sphere_push(*c, RADIUS + 0.06).is_some()) {
                    now.insert(*uid);
                }
            }
            let entered: Vec<u64> = now.difference(&g.players[i].touching).copied().collect();
            g.players[i].touching = now.clone();
            let id = g.players[i].id;
            for uid in entered {
                let Some((_, _, bs)) = shapes.iter().find(|s| s.0 == uid) else { continue };
                self.game_touch(g, id, uid, bs.clone(), true);
            }
            // Kill bricks and enemies kill while touched, not only on entry.
            for uid in &now {
                if let Some((_, _, bs)) = shapes.iter().find(|s| s.0 == *uid) {
                    if bs.iter().any(|b| matches!(b, Behavior::Kill | Behavior::Enemy { .. })) {
                        self.game_kill(g, id, true);
                    }
                }
            }
        }
    }

    /// A player started touching an object with behaviours.
    pub fn game_touch(&mut self, g: &mut GameRun, player: u32, uid: u64, bs: Vec<Behavior>, local: bool) {
        let Some(pi) = g.players.iter().position(|p| p.id == player) else { return };
        let at = g.players[pi].pos + Vec3::Z * 0.5;
        let host_side = !g.client;
        for b in &bs {
            match b {
                Behavior::JumpPad { power } if local => {
                    g.players[pi].vel.z = *power;
                    g.players[pi].grounded = false;
                    self.game_sound(g, Sound::Boing, at);
                    self.game_fx(g, ImpactFx::Stars, at);
                }
                Behavior::SpeedPad { boost, seconds } if local => {
                    g.players[pi].boost = *boost;
                    g.players[pi].boost_t = *seconds;
                    self.game_sound(g, Sound::Pop, at);
                    self.game_fx(g, ImpactFx::Electric, at);
                }
                Behavior::Teleport { target } if local => {
                    if let Some((dest, tuid)) = self.scene.objects.iter().find(|o| o.name == *target && o.uid != uid).map(|t| (top_of(t) + Vec3::Z * 0.1, t.uid)) {
                        self.game_fx(g, ImpactFx::Magic, at);
                        g.players[pi].pos = dest;
                        g.players[pi].vel = Vec3::ZERO;
                        g.players[pi].touching.insert(tuid);
                        self.game_fx(g, ImpactFx::Magic, dest + Vec3::Z * 0.5);
                        self.game_sound(g, Sound::Pop, dest);
                    }
                }
                Behavior::Checkpoint if local => {
                    if let Some(o) = self.scene.objects.iter().find(|o| o.uid == uid) {
                        let top = top_of(o) + Vec3::Z * 0.05;
                        if g.players[pi].checkpoints.insert(uid) {
                            g.players[pi].spawn = top;
                            self.game_fx(g, ImpactFx::Sparks, top + Vec3::Z * 0.3);
                            self.game_sound(g, Sound::Clink, top);
                            g.banner = Some(("Checkpoint!".into(), 1.2));
                        } else {
                            g.players[pi].spawn = top;
                        }
                    }
                }
                Behavior::TouchSound { sound } if local => self.game_sound(g, *sound, at),
                Behavior::Coin { points } => {
                    if g.client {
                        // The host decides; hide it right away so it feels instant.
                        g.touch_out.push(uid);
                        if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) {
                            o.visible = false;
                        }
                        if self.phys_world.sound {
                            self.play_sound(Sound::Pop, 0.8);
                        }
                    } else if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid && o.visible) {
                        o.visible = false;
                        let c = o.pos;
                        g.players[pi].score += points;
                        self.game_fx(g, ImpactFx::Stars, c);
                        self.game_sound(g, Sound::Pop, c);
                        self.scripts_event(crate::script::ScriptEv::Collected { uid, player });
                    }
                }
                Behavior::Goal => {
                    if g.client {
                        g.touch_out.push(uid);
                    } else if !g.players[pi].won {
                        self.game_win(g, player);
                    }
                }
                Behavior::Script { .. } if host_side => {}
                _ => {}
            }
        }
        if host_side && bs.iter().any(|b| matches!(b, Behavior::Script { .. })) {
            // Scripts run once the game is stored back in `self` (end of the frame).
            self.pending_touch.push((uid, player));
        }
    }

    pub fn game_win(&mut self, g: &mut GameRun, player: u32) {
        let Some(p) = g.players.iter_mut().find(|p| p.id == player) else { return };
        if p.won {
            return;
        }
        p.won = true;
        let name = p.name.clone();
        let at = p.pos + Vec3::Z * 1.5;
        self.game_fx(g, ImpactFx::Confetti, at);
        self.game_fx(g, ImpactFx::Stars, at);
        self.game_sound(g, Sound::Boing, at);
        let msg = if g.players.len() > 1 { format!("{name} wins!") } else { self.game_settings.win_message.clone() };
        g.over = Some(msg.clone());
        g.events.push(GameEvent::Over { text: msg });
        let hook = self.discord_announce.then(|| format!("🏆 **{name}** won **{}** in Zalinius!", self.game_settings.title));
        if let Some(h) = hook {
            self.discord_post(h);
        }
    }

    /// Score and time rules (host).
    fn game_rules(&mut self, g: &mut GameRun) {
        let st = self.game_settings.clone();
        if st.score_to_win > 0 {
            if let Some(id) = g.players.iter().find(|p| p.score >= st.score_to_win && !p.won).map(|p| p.id) {
                self.game_win(g, id);
            }
        }
        if st.time_limit > 0.0 && g.time >= st.time_limit && g.over.is_none() {
            let best = g.players.iter().max_by_key(|p| p.score).cloned();
            let msg = match best {
                Some(b) if g.players.len() > 1 && b.score > 0 => format!("Time's up! {} wins with {}", b.name, b.score),
                _ => "Time's up!".to_string(),
            };
            g.over = Some(msg.clone());
            g.events.push(GameEvent::Over { text: msg });
        }
    }

    /// The Play mode camera (None when not playing).
    pub fn game_render_view(&self, vp: Rect) -> Option<RenderView> {
        let g = self.game.as_ref()?;
        let p = g.local()?;
        let shake = self.fx.shake_offset();
        let st = &self.game_settings;
        if st.camera == CamMode::Scene {
            let fr = self.camera_frame(vp, 1.0);
            if let Some(rv) = self.camera_render_view(vp, fr) {
                return Some(rv);
            }
        }
        let head = p.pos + Vec3::Z * 1.55;
        let (yaw, pitch) = (g.cam_yaw, g.cam_pitch.to_radians());
        let dir = vec3(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
        let (eye, target) = match st.camera {
            CamMode::First => {
                let e = p.pos + Vec3::Z * 1.62;
                (e, e - dir)
            }
            CamMode::Top => {
                let d = vec3(0.35 * yaw.cos(), 0.35 * yaw.sin(), 1.0).normalize();
                (head + d * g.cam_dist, head)
            }
            _ => {
                // Pull the camera in front of walls.
                let mut dist = g.cam_dist;
                let cols = self.game_colliders();
                for (_, c) in &cols {
                    if let Some(t) = c.ray(head, dir, dist) {
                        if t > 0.3 {
                            dist = dist.min(t - 0.25);
                        }
                    }
                }
                (head + dir * dist.max(0.8), head)
            }
        };
        Some(RenderView::new(vp, eye + shake, target + shake, Vec3::Z, 1.0, false))
    }

    // ------------------------------------------------------------------ drawing

    /// Draws every player's blocky avatar (inside the 3D pass).
    pub fn draw_players(&self, batch: &mut crate::app::Batch, rv: &RenderView) {
        let Some(g) = &self.game else { return };
        let first = self.game_settings.camera == CamMode::First;
        for p in &g.players {
            if p.dead > 0.0 || (p.local && first) {
                continue;
            }
            let base = Mat4::from_rotation_translation(Quat::from_rotation_z(p.yaw), p.pos);
            self.draw_character(batch, rv, base, p);
        }
        batch.flush();
    }

    /// The player character: a rounded figure with a face, hair, sleeves, hands
    /// and shoes; knees and elbows bend as it walks. `base`: feet, facing +X.
    fn draw_character(&self, batch: &mut crate::app::Batch, rv: &RenderView, base: Mat4, p: &Player) {
        let t = get_time() as f32;
        let swing = p.walk.sin() * 0.65 * p.walk_amt;
        let air = if p.grounded { 0.0 } else { 0.45 };
        // Idle breathing and a little bounce when walking.
        let bob = (t * 2.2 + p.id as f32).sin() * 0.008 * (1.0 - p.walk_amt) + (p.walk * 2.0).cos().abs() * 0.03 * p.walk_amt;
        let shirt = p.color;
        let pants = Color::new(0.16 + shirt.r * 0.12, 0.18 + shirt.g * 0.1, 0.3 + shirt.b * 0.12, 1.0);
        let shoe = Color::from_rgba(38, 38, 46, 255);
        let skin = [Color::from_rgba(246, 205, 168, 255), Color::from_rgba(224, 172, 128, 255), Color::from_rgba(178, 122, 82, 255), Color::from_rgba(120, 80, 54, 255)][p.id as usize % 4];
        let hair = [Color::from_rgba(70, 46, 30, 255), Color::from_rgba(28, 24, 24, 255), Color::from_rgba(196, 150, 84, 255), Color::from_rgba(150, 62, 36, 255), Color::from_rgba(52, 40, 34, 255)][(p.id as usize / 4 + p.id as usize) % 5];
        let body = base * Mat4::from_translation(vec3(0.0, 0.0, bob));
        let ell = |batch: &mut crate::app::Batch, m: Mat4, c: Vec3, r: Vec3, col: Color| self.shade_ellipsoid(batch, rv, m * Mat4::from_translation(c), r, col);
        // Legs: thigh, shin (knee bends on the back swing), shoe.
        for (side, sw) in [(1.0f32, swing + air), (-1.0, -swing - air * 0.3)] {
            let knee = (-sw).max(0.0) * 1.1 + air * 0.9 + 0.05;
            let hip = body * Mat4::from_translation(vec3(0.0, 0.11 * side, 0.86)) * Mat4::from_rotation_y(sw);
            ell(batch, hip, vec3(0.0, 0.0, -0.2), vec3(0.095, 0.095, 0.25), pants);
            let kn = hip * Mat4::from_translation(vec3(0.0, 0.0, -0.42)) * Mat4::from_rotation_y(knee);
            ell(batch, kn, vec3(0.0, 0.0, -0.19), vec3(0.085, 0.085, 0.23), pants);
            let ankle = kn * Mat4::from_translation(vec3(0.0, 0.0, -0.38)) * Mat4::from_rotation_y(-knee * 0.6 - sw * 0.3);
            self.shade_box(batch, rv, ankle * Mat4::from_translation(vec3(0.06, 0.0, -0.02)), vec3(0.14, 0.075, 0.045), shoe);
            ell(batch, ankle, vec3(0.13, 0.0, -0.01), vec3(0.08, 0.075, 0.05), shoe);
        }
        // Hips, torso, belt, neck.
        ell(batch, body, vec3(0.0, 0.0, 0.92), vec3(0.15, 0.23, 0.14), pants);
        self.shade_box(batch, rv, body * Mat4::from_translation(vec3(0.0, 0.0, 0.99)), vec3(0.155, 0.225, 0.025), Color::new(pants.r * 0.6, pants.g * 0.6, pants.b * 0.6, 1.0));
        let lean = Mat4::from_rotation_y(p.walk_amt * 0.08);
        let chest = body * Mat4::from_translation(vec3(0.0, 0.0, 0.98)) * lean;
        ell(batch, chest, vec3(0.0, 0.0, 0.2), vec3(0.135, 0.2, 0.25), shirt);
        ell(batch, chest, vec3(0.0, 0.0, 0.36), vec3(0.14, 0.25, 0.13), shirt);
        ell(batch, chest, vec3(0.0, 0.0, 0.5), vec3(0.065, 0.065, 0.08), skin);
        // Arms: sleeve, forearm (elbow bends a little), hand.
        for (side, sw) in [(1.0f32, -swing - air * 2.0), (-1.0, swing - air * 2.0)] {
            let sh = chest * Mat4::from_translation(vec3(0.0, 0.27 * side, 0.42)) * Mat4::from_rotation_x(0.1 * side) * Mat4::from_rotation_y(sw);
            ell(batch, sh, vec3(0.0, 0.0, -0.14), vec3(0.07, 0.07, 0.17), shirt);
            let el = sh * Mat4::from_translation(vec3(0.0, 0.0, -0.31)) * Mat4::from_rotation_y(-0.25 - sw.abs() * 0.3);
            ell(batch, el, vec3(0.0, 0.0, -0.13), vec3(0.06, 0.06, 0.15), skin);
            ell(batch, el, vec3(0.0, 0.0, -0.3), vec3(0.06, 0.05, 0.07), skin);
        }
        // Head, hair, face.
        let head = chest * Mat4::from_translation(vec3(0.0, 0.0, 0.76)) * Mat4::from_rotation_y(-p.walk_amt * 0.06);
        ell(batch, head, Vec3::ZERO, vec3(0.2, 0.19, 0.21), skin);
        ell(batch, head, vec3(-0.035, 0.0, 0.06), vec3(0.205, 0.205, 0.18), hair);
        ell(batch, head, vec3(0.12, 0.0, 0.13), vec3(0.1, 0.16, 0.06), hair);
        for y in [-0.075f32, 0.075] {
            ell(batch, head, vec3(0.172, y, 0.0), vec3(0.025, 0.04, 0.048), WHITE);
            ell(batch, head, vec3(0.192, y, -0.004), vec3(0.012, 0.024, 0.03), Color::from_rgba(30, 34, 48, 255));
            ell(batch, head, vec3(0.168, y, 0.07), vec3(0.015, 0.045, 0.012), hair);
        }
        ell(batch, head, vec3(0.2, 0.0, -0.035), vec3(0.025, 0.025, 0.03), Color::new(skin.r * 0.92, skin.g * 0.85, skin.b * 0.82, 1.0));
        ell(batch, head, vec3(0.175, 0.0, -0.105), vec3(0.015, 0.05, 0.014), Color::from_rgba(150, 70, 70, 255));
        for y in [-0.19f32, 0.19] {
            ell(batch, head, vec3(0.0, y, -0.01), vec3(0.035, 0.025, 0.05), skin);
        }
    }

    /// A smooth-shaded ellipsoid with radii `r` (local axes of `m`).
    pub fn shade_ellipsoid(&self, batch: &mut crate::app::Batch, rv: &RenderView, m: Mat4, r: Vec3, col: Color) {
        const SEG: usize = 14;
        const RINGS: usize = 9;
        let nm = m.inverse().transpose();
        let mut grid = [[(Vec3::ZERO, BLACK); SEG + 1]; RINGS + 1];
        for (i, row) in grid.iter_mut().enumerate() {
            let th = std::f32::consts::PI * i as f32 / RINGS as f32;
            for (j, cell) in row.iter_mut().enumerate() {
                let ph = std::f32::consts::TAU * j as f32 / SEG as f32;
                let u = vec3(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
                let p = m.transform_point3(u * r);
                let n = nm.transform_vector3(u / r).normalize_or_zero();
                let mut c = self.shade_color(col, n, p, rv, self.shading, 0.0, 0.6);
                if !self.fx.lights.is_empty() {
                    let l = self.fx.light_at(p, n);
                    c = Color::new((c.r + col.r * l.x).min(1.0), (c.g + col.g * l.y).min(1.0), (c.b + col.b * l.z).min(1.0), 1.0);
                }
                *cell = (p, c);
            }
        }
        for i in 0..RINGS {
            for j in 0..SEG {
                let (a, b, c, d) = (grid[i][j], grid[i][j + 1], grid[i + 1][j + 1], grid[i + 1][j]);
                batch.tri3([a.0, d.0, c.0], [a.1, d.1, c.1]);
                batch.tri3([a.0, c.0, b.0], [a.1, c.1, b.1]);
            }
        }
    }

    /// A shaded box (12 triangles) with centre/rotation from `m`.
    pub fn shade_box(&self, batch: &mut crate::app::Batch, rv: &RenderView, m: Mat4, h: Vec3, col: Color) {
        let faces = [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (-Vec3::X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (-Vec3::Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (-Vec3::Z, Vec3::Y, Vec3::X),
        ];
        for (n, u, v) in faces {
            let c = n * h;
            let (u, v) = (u * h, v * h);
            let pts = [c - u - v, c + u - v, c + u + v, c - u + v].map(|p| m.transform_point3(p));
            let wn = m.transform_vector3(n).normalize_or_zero();
            let mid = (pts[0] + pts[2]) * 0.5;
            let shade = self.shade_color(col, wn, mid, rv, self.shading, 0.0, 0.6);
            let shade = if self.fx.lights.is_empty() {
                shade
            } else {
                let l = self.fx.light_at(mid, wn);
                Color::new((shade.r + col.r * l.x).min(1.0), (shade.g + col.g * l.y).min(1.0), (shade.b + col.b * l.z).min(1.0), 1.0)
            };
            // Wind the quad so its front faces outward.
            if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(wn) >= 0.0 {
                batch.tri(pts[0], pts[1], pts[2], shade);
                batch.tri(pts[0], pts[2], pts[3], shade);
            } else {
                batch.tri(pts[0], pts[2], pts[1], shade);
                batch.tri(pts[0], pts[3], pts[2], shade);
            }
        }
    }

    pub fn jump_button(&self) -> (Vec2, f32) {
        let s = self.s();
        let r = 42.0 * s;
        (vec2(screen_width() - self.safe[2] - r - 28.0 * s, screen_height() - self.safe[3] - r - 34.0 * s), r)
    }

    pub fn game_stop_button(&self) -> Rect {
        let s = self.s();
        Rect::new(self.safe[0] + 12.0 * s, self.safe[1] + 12.0 * s, 88.0 * s, 34.0 * s)
    }

    pub fn game_team_button(&self) -> Rect {
        let s = self.s();
        Rect::new(self.safe[0] + 108.0 * s, self.safe[1] + 12.0 * s, 112.0 * s, 34.0 * s)
    }

    fn over_game_ui(&self, p: Vec2) -> bool {
        let pad = |r: Rect| Rect::new(r.x - 6.0, r.y - 6.0, r.w + 12.0, r.h + 12.0);
        hit_r(pad(self.game_stop_button()), p) || hit_r(pad(self.game_team_button()), p) || self.game.as_ref().map_or(false, |g| g.over.is_some() && hit_r(self.game_again_button(), p))
    }

    pub fn game_again_button(&self) -> Rect {
        let s = self.s();
        let (w, h) = (180.0 * s, 44.0 * s);
        Rect::new(screen_width() / 2.0 - w / 2.0, screen_height() * 0.5 + 40.0 * s, w, h)
    }

    /// Fullscreen Play mode: the game view and its HUD.
    pub fn draw_game(&mut self) {
        let s = self.s();
        let (sw, sh) = (screen_width(), screen_height());
        let vp = Rect::new(0.0, 0.0, sw, sh);
        self.lay.viewport = vp;
        let top = lighten(self.world_color, 0.1);
        draw_rectangle(0.0, 0.0, sw, sh * 0.5, top);
        draw_rectangle(0.0, sh * 0.5, sw, sh * 0.5, self.world_color);
        let Some(rv) = self.game_render_view(vp) else { return };
        self.draw_scene(&rv, crate::app::Shading::Material, false);
        let Some(g) = self.game.as_ref() else { return };
        let fs = self.fs();
        // Labels and name tags.
        for o in &self.scene.objects {
            if !o.visible {
                continue;
            }
            for b in &o.behaviors {
                if let Behavior::Label { text } = b {
                    if let Some(sp) = rv.project(top_of(o) + Vec3::Z * 0.4) {
                        let w = self.fonts.width(text, fs * 1.1) + 16.0 * s;
                        round_rect(Rect::new(sp.x - w / 2.0, sp.y - 13.0 * s, w, 26.0 * s), 8.0 * s, Color::new(0.0, 0.0, 0.0, 0.55));
                        self.fonts.draw_centered(text, sp.x, sp.y, fs * 1.1, WHITE);
                    }
                }
            }
        }
        if self.game_settings.show_names {
            for p in &g.players {
                if p.local || p.dead > 0.0 {
                    continue;
                }
                if let Some(sp) = rv.project(p.pos + Vec3::Z * 2.2) {
                    let w = self.fonts.width(&p.name, fs) + 14.0 * s;
                    round_rect(Rect::new(sp.x - w / 2.0, sp.y - 11.0 * s, w, 22.0 * s), 7.0 * s, Color::new(0.0, 0.0, 0.0, 0.5));
                    self.fonts.draw_centered(&p.name, sp.x, sp.y, fs, p.color);
                }
            }
        }
        // Top-left buttons.
        let sb = self.game_stop_button();
        round_rect(sb, 8.0 * s, hex(0xb03a3a));
        icon(Icon::Stop, vec2(sb.x + 16.0 * s, sb.center().y), 13.0 * s, WHITE);
        self.fonts.draw("Stop", sb.x + 30.0 * s, sb.center().y, fs, WHITE);
        let tb = self.game_team_button();
        let peers = self.net.as_ref().map_or(0, |n| n.peers.len());
        round_rect(tb, 8.0 * s, Color::new(0.0, 0.0, 0.0, 0.5));
        self.fonts.draw_centered(&if peers > 0 { format!("Players {}", peers + 1) } else { "Multiplayer".to_string() }, tb.center().x, tb.center().y, fs, WHITE);
        // Score / time.
        let mut y = self.safe[1] + 14.0 * s;
        let me = g.local().cloned();
        if let Some(me) = &me {
            let txt = format!("★ {}", me.score);
            let w = self.fonts.width(&txt, fs * 1.3) + 22.0 * s;
            let r = Rect::new(sw - self.safe[2] - w - 12.0 * s, y, w, 34.0 * s);
            round_rect(r, 8.0 * s, Color::new(0.0, 0.0, 0.0, 0.5));
            self.fonts.draw_centered(&txt, r.center().x, r.center().y, fs * 1.3, hex(0xffd84a));
            y += 40.0 * s;
        }
        let tl = self.game_settings.time_limit;
        let shown = if tl > 0.0 { (tl - g.time).max(0.0) } else { g.time };
        let txt = format!("{}:{:02}", shown as i32 / 60, shown as i32 % 60);
        let w = self.fonts.width(&txt, fs * 1.1) + 20.0 * s;
        let r = Rect::new(sw - self.safe[2] - w - 12.0 * s, y, w, 28.0 * s);
        round_rect(r, 8.0 * s, Color::new(0.0, 0.0, 0.0, 0.4));
        self.fonts.draw_centered(&txt, r.center().x, r.center().y, fs * 1.1, if tl > 0.0 && shown < 10.0 { hex(0xff6060) } else { WHITE });
        y += 34.0 * s;
        // Leaderboard.
        if g.players.len() > 1 {
            let mut ps: Vec<&Player> = g.players.iter().collect();
            ps.sort_by_key(|p| -p.score);
            let w = 170.0 * s;
            let r = Rect::new(sw - self.safe[2] - w - 12.0 * s, y, w, (ps.len() as f32 * 22.0 + 10.0) * s);
            round_rect(r, 8.0 * s, Color::new(0.0, 0.0, 0.0, 0.4));
            for (i, p) in ps.iter().enumerate() {
                let cy = r.y + (16.0 + i as f32 * 22.0) * s;
                draw_circle(r.x + 14.0 * s, cy, 5.0 * s, p.color);
                self.fonts.draw_fit(&p.name, r.x + 26.0 * s, cy, fs, w - 70.0 * s, WHITE);
                self.fonts.draw_right(&p.score.to_string(), r.x + w - 10.0 * s, cy, fs, hex(0xffd84a));
            }
        }
        // Chat lines.
        if let Some(n) = &self.net {
            let now = get_time();
            let lines: Vec<&crate::net::ChatLine> = n.chat.iter().rev().take(5).filter(|c| now - c.time < 12.0).collect();
            let mut cy = sh * 0.42;
            for c in lines.into_iter().rev() {
                let t = format!("{}: {}", c.from, c.text);
                let w = self.fonts.width(&t, fs) + 14.0 * s;
                round_rect(Rect::new(10.0 * s, cy - 11.0 * s, w, 22.0 * s), 6.0 * s, Color::new(0.0, 0.0, 0.0, 0.45));
                self.fonts.draw(&t, 17.0 * s, cy, fs, c.color);
                cy += 25.0 * s;
            }
        }
        // Banner.
        if let Some((t, left)) = &g.banner {
            let a = left.min(0.4) / 0.4;
            for (i, line) in t.lines().enumerate() {
                let size = if i == 0 { fs * 2.0 } else { fs * 1.1 };
                let cy = sh * 0.24 + i as f32 * 34.0 * s;
                self.fonts.draw_centered(line, sw / 2.0 + 2.0 * s, cy + 2.0 * s, size, Color::new(0.0, 0.0, 0.0, 0.6 * a));
                self.fonts.draw_centered(line, sw / 2.0, cy, size, Color::new(1.0, 1.0, 1.0, a));
            }
        }
        // Death flash.
        if let Some(me) = &me {
            if me.dead > 0.0 {
                draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.6, 0.0, 0.0, (me.dead / 1.2).min(1.0) * 0.35));
                self.fonts.draw_centered("Respawning...", sw / 2.0, sh / 2.0, fs * 1.6, WHITE);
            }
            if me.boost_t > 0.0 {
                self.fonts.draw_centered(&format!("SPEED {:.0}s", me.boost_t.ceil()), sw / 2.0, sh - 30.0 * s, fs * 1.2, hex(0x80d0ff));
            }
        }
        // Game over.
        if let Some(t) = &g.over {
            let a = (g.win_t * 2.0).min(1.0);
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.35 * a));
            self.fonts.draw_centered(t, sw / 2.0 + 3.0 * s, sh * 0.42 + 3.0 * s, fs * 2.6, Color::new(0.0, 0.0, 0.0, 0.6 * a));
            self.fonts.draw_centered(t, sw / 2.0, sh * 0.42, fs * 2.6, Color::new(1.0, 0.85, 0.3, a));
            if !g.client {
                let r = self.game_again_button();
                round_rect(r, 10.0 * s, hex(0x2f8f4e));
                self.fonts.draw_centered("Play Again", r.center().x, r.center().y, fs * 1.2, WHITE);
            } else {
                self.fonts.draw_centered("Waiting for the host...", sw / 2.0, sh * 0.5 + 60.0 * s, fs, WHITE);
            }
        }
        // First-person crosshair.
        if self.game_settings.camera == CamMode::First {
            draw_circle(sw / 2.0, sh / 2.0, 3.0 * s, Color::new(1.0, 1.0, 1.0, 0.8));
        }
        // Touch controls.
        if self.mobile || self.ptr.touch {
            let base = vec2(self.safe[0] + 110.0 * s, sh - self.safe[3] - 120.0 * s);
            let (o, c, sprint) = match g.joy {
                Some((_, o, c)) => (o, o + (c - o).clamp_length_max(60.0 * s), (c - o).length() > 72.0 * s),
                None => (base, base, false),
            };
            let on = g.joy.is_some();
            draw_circle(o.x, o.y, 62.0 * s, Color::new(0.0, 0.0, 0.0, if on { 0.28 } else { 0.16 }));
            draw_circle_lines(o.x, o.y, 62.0 * s, 2.5 * s, if sprint { Color::new(0.35, 0.9, 0.55, 0.9) } else { Color::new(1.0, 1.0, 1.0, 0.4) });
            draw_circle(c.x, c.y, 28.0 * s, Color::new(1.0, 1.0, 1.0, if on { 0.8 } else { 0.45 }));
            if sprint {
                self.fonts.draw_centered("Sprint", o.x, o.y - 76.0 * s, fs, Color::new(0.35, 0.9, 0.55, 1.0));
            }
            let (jc, jr) = self.jump_button();
            let held = g.jump_touch.is_some();
            draw_circle(jc.x, jc.y, jr, Color::new(1.0, 1.0, 1.0, if held { 0.4 } else { 0.2 }));
            draw_circle_lines(jc.x, jc.y, jr, 2.0 * s, Color::new(1.0, 1.0, 1.0, 0.5));
            self.fonts.draw_centered("Jump", jc.x, jc.y, fs * 1.1, WHITE);
        }
        // Script errors (host).
        if let Some(e) = g.log.iter().rev().find(|l| l.starts_with("Script error")) {
            self.fonts.draw_fit(e, 12.0 * s, sh - 14.0 * s, fs * 0.9, sw - 24.0 * s, hex(0xff8080));
        }
        self.draw_toast();
    }

    /// Clicks on the HUD buttons (called before the game frame).
    pub fn game_hud_input(&mut self) {
        let pressed_at = |app: &App| -> Option<Vec2> {
            if app.ptr.pressed {
                return Some(app.ptr.pos);
            }
            crate::app::live_touches().iter().find(|t| t.phase == TouchPhase::Started).map(|t| t.position)
        };
        let Some(p) = pressed_at(self) else { return };
        if hit_r(self.game_stop_button(), p) {
            self.ptr.cancel = true;
            if self.game.as_ref().map_or(false, |g| g.client) {
                // A client leaves the game (stays in the session).
                self.game_stop(false);
            } else {
                self.game_stop(true);
            }
        } else if hit_r(self.game_team_button(), p) {
            self.ptr.cancel = true;
            self.modal = crate::app::Modal::Team;
        } else if self.game.as_ref().map_or(false, |g| g.over.is_some() && !g.client) && hit_r(self.game_again_button(), p) {
            self.ptr.cancel = true;
            self.game_restart();
        }
    }

    pub fn game_restart(&mut self) {
        let client = self.game.as_ref().map_or(false, |g| g.client);
        self.game_stop(false);
        self.game_start(client);
    }
}

fn hit_r(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

/// Game parts for the Add menu.
named_enum!(GamePart { SpawnPoint => "Spawn Point", Coin => "Coin", KillBrick => "Kill Brick", JumpPad => "Jump Pad", SpeedPad => "Speed Pad", Checkpoint => "Checkpoint", Goal => "Goal", MovingPlatform => "Moving Platform", Spinner => "Spinner", Enemy => "Enemy", Teleporter => "Teleporter", Campfire => "Campfire", Torch => "Torch", Fountain => "Fountain", Portal => "Magic Portal", Sign => "Sign" });

impl GamePart {
    pub fn make(self, name: String, at: Vec3) -> Object {
        let c = |h: u32| Color::from_rgba((h >> 16) as u8, (h >> 8) as u8, h as u8, 255);
        let (kind, scale, col, bs): (Kind, Vec3, u32, Vec<Behavior>) = match self {
            GamePart::SpawnPoint => (Kind::Cylinder, vec3(1.0, 1.0, 0.08), 0x3b8bff, vec![Behavior::Spawn]),
            GamePart::Coin => (Kind::Cylinder, vec3(0.3, 0.3, 0.05), 0xffc928, vec![Behavior::Coin { points: 1 }]),
            GamePart::KillBrick => (Kind::Cube, vec3(1.0, 1.0, 0.1), 0xff2a2a, vec![Behavior::Kill, Behavior::Emitter { effect: Emit::Sparkles, size: 0.3, rate: 0.3 }]),
            GamePart::JumpPad => (Kind::Cylinder, vec3(0.6, 0.6, 0.1), 0x3bff8a, vec![Behavior::JumpPad { power: d_jump() }]),
            GamePart::SpeedPad => (Kind::Cube, vec3(0.8, 0.8, 0.05), 0x3bd5ff, vec![Behavior::SpeedPad { boost: d_boost(), seconds: d_secs() }]),
            GamePart::Checkpoint => (Kind::Cylinder, vec3(0.8, 0.8, 0.1), 0xe7e7e7, vec![Behavior::Checkpoint]),
            GamePart::Goal => (Kind::Cube, vec3(1.0, 1.0, 0.1), 0xffd700, vec![Behavior::Goal, Behavior::Emitter { effect: Emit::Sparkles, size: 0.8, rate: 1.0 }]),
            GamePart::MovingPlatform => (Kind::Cube, vec3(1.2, 1.2, 0.15), 0xa36bff, vec![Behavior::Mover { offset: d_offset(), period: d_period() }]),
            GamePart::Spinner => (Kind::Cube, vec3(2.5, 0.15, 0.15), 0xff8a3b, vec![Behavior::Spin { speed: vec3(0.0, 0.0, 120.0) }, Behavior::Kill]),
            GamePart::Enemy => (Kind::Cube, vec3(0.35, 0.35, 0.35), 0x8a1f2d, vec![Behavior::Enemy { speed: d_enemy_speed(), range: d_range() }]),
            GamePart::Teleporter => (Kind::Cylinder, vec3(0.6, 0.6, 0.05), 0xc04dff, vec![Behavior::Teleport { target: String::new() }, Behavior::Emitter { effect: Emit::Magic, size: 0.5, rate: 0.6 }]),
            GamePart::Campfire => (Kind::Cylinder, vec3(0.45, 0.45, 0.08), 0x5a3a22, vec![Behavior::Emitter { effect: Emit::Campfire, size: 0.5, rate: 1.0 }]),
            GamePart::Torch => (Kind::Cylinder, vec3(0.06, 0.06, 0.6), 0x6b4a2a, vec![Behavior::Emitter { effect: Emit::Torch, size: 0.35, rate: 1.0 }]),
            GamePart::Fountain => (Kind::Cylinder, vec3(0.8, 0.8, 0.25), 0x9aa3ad, vec![Behavior::Emitter { effect: Emit::Fountain, size: 0.6, rate: 1.0 }]),
            GamePart::Portal => (Kind::Torus, vec3(0.9, 0.9, 0.9), 0x6a3bff, vec![Behavior::Emitter { effect: Emit::Magic, size: 0.8, rate: 1.0 }, Behavior::Spin { speed: vec3(0.0, 0.0, 40.0) }]),
            GamePart::Sign => (Kind::Cube, vec3(0.6, 0.06, 0.35), 0xc69c6d, vec![Behavior::Label { text: "Welcome!".into() }]),
        };
        let mut o = Object::new(name, kind);
        o.scale = scale;
        o.color = c(col);
        o.pos = at;
        o.behaviors = bs;
        match self {
            GamePart::Coin => {
                o.rot = vec3(90.0, 0.0, 0.0);
                o.metallic = 0.8;
                o.roughness = 0.25;
                o.emission = 0.4;
            }
            GamePart::KillBrick | GamePart::Goal | GamePart::JumpPad | GamePart::SpeedPad => o.emission = 0.5,
            GamePart::Portal => {
                o.rot = vec3(90.0, 0.0, 0.0);
                o.emission = 1.0;
            }
            GamePart::Torch => o.pos.z = at.z.max(0.6),
            GamePart::Sign => o.pos.z = at.z.max(1.2),
            _ => {}
        }
        if matches!(self, GamePart::SpawnPoint | GamePart::Checkpoint | GamePart::JumpPad | GamePart::Campfire | GamePart::Fountain | GamePart::Teleporter | GamePart::SpeedPad | GamePart::KillBrick | GamePart::Goal) {
            // Pads sit on the ground.
            o.pos.z = at.z.min(scale.z.max(0.05));
        }
        o.touch();
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaviors_round_trip_json() {
        for b in Behavior::defaults() {
            let j = serde_json::to_string(&b).unwrap();
            let back: Behavior = serde_json::from_str(&j).unwrap();
            assert_eq!(b, back);
            assert_eq!(Behavior::from_key(b.key()).map(|x| x.key()), Some(b.key()));
        }
        let b: Behavior = serde_json::from_str(r#"{"type":"coin"}"#).unwrap();
        assert_eq!(b, Behavior::Coin { points: 1 });
        assert_eq!(Behavior::from_key("lava").unwrap().key(), "kill");
    }

    #[test]
    fn sphere_push_box() {
        let c = Collider { center: Vec3::ZERO, axes: Mat3::IDENTITY, shape: crate::physics::Shape::Box(vec3(1.0, 1.0, 0.5)) };
        // Resting on top.
        let (n, d) = c.sphere_push(vec3(0.2, 0.0, 0.8), 0.35).unwrap();
        assert!(n.z > 0.99 && (d - 0.05).abs() < 1e-4);
        assert!(c.sphere_push(vec3(0.0, 0.0, 0.9), 0.35).is_none());
        // Ray from above hits the top.
        let t = c.ray(vec3(0.0, 0.0, 5.0), -Vec3::Z, 10.0).unwrap();
        assert!((t - 4.5).abs() < 1e-4);
    }
}
