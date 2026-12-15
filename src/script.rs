//! Game scripts (Properties → Game → Script), written in Rhai — a small, Rust-like
//! scripting language. A script belongs to an object (`this`) and may define:
//!
//! ```text
//! fn start() { ... }            // when Play starts
//! fn update(dt) { ... }         // every frame (dt = seconds)
//! fn touched(player) { ... }    // a player touched this object
//! fn collected(player) { ... }  // a player collected this coin
//! ```
//!
//! `this` is the object: `this.pos`, `this.rot`, `this.scale`, `this.color`,
//! `this.visible`, `this.velocity`, `this.name`, `this.move(x, y, z)`,
//! `this.rotate(x, y, z)`, `this.push(x, y, z)`, `this.destroy()`, and any custom
//! value you like (`this.count += 1`). Players have `name`, `pos`, `score`,
//! `velocity`, `kill()`, `win()`. Globals: `find(name)`, `players()`,
//! `spawn_part(part, pos)`, `message(text)`, `chat(text)`, `sound(name)`, `vfx(name, pos)`,
//! `explode(pos)`, `time()`, `random()`, `random(a, b)`, `vec3(x, y, z)`,
//! `store(key, value)`, `load(key)`, `end_game(text)`, `print(x)`.

use crate::app::App;
use crate::game::{Behavior, GameEvent};
use crate::physics::{ImpactFx, Sound};
use crate::scene::{next_id, Object};
use macroquad::prelude::*;
use rhai::{CallFnOptions, Dynamic, Engine, EvalAltResult, Map, Scope, AST};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Ready-made scripts for the editor's Templates menu (and for AIs to learn from).
pub const TEMPLATES: &[(&str, &str)] = &[
    (
        "Hello (touch message)",
        r#"// Shows a message when a player touches this object.
fn touched(player) {
    message("Hi " + player.name + "!");
    sound("pop");
}
"#,
    ),
    (
        "Spinner",
        r#"// Spins this object; faster each time it is touched.
fn start() {
    this.speed = 90.0;
}

fn update(dt) {
    this.rotate(0.0, 0.0, this.speed * dt);
}

fn touched(player) {
    this.speed += 90.0;
    vfx("sparks", this.pos);
}
"#,
    ),
    (
        "Door that opens with coins",
        r#"// A door that slides up once a player has 3 coins.
fn start() {
    this.open = false;
}

fn touched(player) {
    if this.open { return; }
    if player.score >= 3 {
        this.open = true;
        this.move(0.0, 0.0, 3.0);
        sound("boing");
        vfx("magic", this.pos);
        message("The door opens!");
    } else {
        message("You need 3 coins (you have " + player.score + ")");
    }
}
"#,
    ),
    (
        "Rising lava",
        r#"// Slowly rises during the game. Add a Kill Brick behaviour too!
fn start() {
    this.start_z = this.pos.z;
}

fn update(dt) {
    let p = this.pos;
    p.z = this.start_z + time() * 0.15;
    this.pos = p;
}
"#,
    ),
    (
        "Coin rain",
        r#"// Drops a coin somewhere nearby every 2 seconds.
fn start() {
    this.next = 2.0;
}

fn update(dt) {
    if time() > this.next {
        this.next = time() + 2.0;
        let p = this.pos + vec3(random(-5.0, 5.0), random(-5.0, 5.0), 6.0);
        spawn_part("coin", p);
    }
}
"#,
    ),
    (
        "Bounce pad",
        r#"// Launches players high into the air.
fn touched(player) {
    let v = player.velocity;
    v.z = 22.0;
    player.velocity = v;
    sound("boing");
    vfx("stars", player.pos);
}
"#,
    ),
    (
        "Disappearing platform",
        r#"// Vanishes a second after being touched, then comes back.
fn start() {
    this.gone_at = -1.0;
}

fn touched(player) {
    if this.gone_at < 0.0 { this.gone_at = time() + 1.0; }
}

fn update(dt) {
    if this.gone_at > 0.0 && time() > this.gone_at {
        this.visible = false;
    }
    if this.gone_at > 0.0 && time() > this.gone_at + 3.0 {
        this.visible = true;
        this.gone_at = -1.0;
        vfx("poof", this.pos);
    }
}
"#,
    ),
    (
        "Countdown race",
        r#"// Announces a countdown, then the first player to touch this wins.
fn start() {
    message("3...", 1.0);
    this.start_at = 3.0;
}

fn update(dt) {
    if this.start_at > 0.0 && time() > this.start_at {
        this.start_at = 0.0;
        message("GO!", 1.0);
        sound("pop");
    }
}

fn touched(player) {
    player.win();
}
"#,
    ),
];

pub enum ScriptEv {
    Start,
    Update(f32),
    Touched { uid: u64, player: u32 },
    Collected { uid: u64, player: u32 },
}

#[derive(Clone, Debug)]
struct OState {
    uid: u64,
    name: String,
    pos: Vec3,
    rot: Vec3,
    scale: Vec3,
    color: Vec3,
    visible: bool,
    vel: Vec3,
    dirty: bool,
    vel_dirty: bool,
}

#[derive(Clone, Debug)]
struct PState {
    id: u32,
    name: String,
    pos: Vec3,
    vel: Vec3,
    score: i32,
    dirty: bool,
}

enum Cmd {
    Spawn { uid: u64, what: String, at: Vec3 },
    Destroy(u64),
    Sound(Sound),
    Fx(ImpactFx, Vec3),
    Banner(String, f32),
    Chat(String),
    Win(u32),
    Kill(u32),
    Over(String),
    Log(String),
}

#[derive(Default)]
struct World {
    objs: Vec<OState>,
    players: Vec<PState>,
    vars: HashMap<u64, Map>,
    store: Map,
    cmds: Vec<Cmd>,
    time: f32,
    rng: u32,
}

impl World {
    fn obj(&mut self, uid: u64) -> Option<&mut OState> {
        self.objs.iter_mut().find(|o| o.uid == uid)
    }
    fn player(&mut self, id: u32) -> Option<&mut PState> {
        self.players.iter_mut().find(|p| p.id == id)
    }
    fn rand(&mut self) -> f32 {
        let mut x = self.rng.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

type W = Rc<RefCell<World>>;

/// A vector for scripts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl From<Vec3> for V3 {
    fn from(v: Vec3) -> Self {
        V3 { x: v.x, y: v.y, z: v.z }
    }
}
impl From<V3> for Vec3 {
    fn from(v: V3) -> Self {
        vec3(v.x, v.y, v.z)
    }
}

/// An object handle for scripts.
#[derive(Clone)]
pub struct Obj {
    uid: u64,
    w: W,
}

/// A player handle for scripts.
#[derive(Clone)]
pub struct Plr {
    id: u32,
    w: W,
}

struct Unit {
    uid: u64,
    name: String,
    ast: AST,
    broken: bool,
}

pub struct Scripts {
    engine: Engine,
    units: Vec<Unit>,
    world: W,
}

fn sound_by_name(n: &str) -> Sound {
    Sound::from_name(n).unwrap_or(Sound::Pop)
}

fn fx_by_name(n: &str) -> ImpactFx {
    match n.to_ascii_lowercase().as_str() {
        "smoke" => ImpactFx::Poof,
        "boom" => ImpactFx::Explosion,
        "lightning" | "zap" => ImpactFx::Electric,
        "love" | "heart" => ImpactFx::Hearts,
        "star" => ImpactFx::Stars,
        "spark" => ImpactFx::Sparks,
        "water" => ImpactFx::Splash,
        other => ImpactFx::from_name(other).unwrap_or(ImpactFx::Stars),
    }
}

fn make_engine(w: &W) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(200_000);
    e.set_max_call_levels(32);
    e.set_max_string_size(10_000);
    e.set_max_array_size(10_000);
    e.set_max_map_size(10_000);

    // Vectors.
    e.register_type_with_name::<V3>("Vec3")
        .register_fn("vec3", |x: f32, y: f32, z: f32| V3 { x, y, z })
        .register_get_set("x", |v: &mut V3| v.x, |v: &mut V3, x: f32| v.x = x)
        .register_get_set("y", |v: &mut V3| v.y, |v: &mut V3, y: f32| v.y = y)
        .register_get_set("z", |v: &mut V3| v.z, |v: &mut V3, z: f32| v.z = z)
        .register_fn("+", |a: V3, b: V3| V3::from(Vec3::from(a) + Vec3::from(b)))
        .register_fn("-", |a: V3, b: V3| V3::from(Vec3::from(a) - Vec3::from(b)))
        .register_fn("*", |a: V3, k: f32| V3::from(Vec3::from(a) * k))
        .register_fn("*", |k: f32, a: V3| V3::from(Vec3::from(a) * k))
        .register_fn("/", |a: V3, k: f32| V3::from(Vec3::from(a) / k))
        .register_fn("length", |a: &mut V3| Vec3::from(*a).length())
        .register_fn("normalize", |a: &mut V3| V3::from(Vec3::from(*a).normalize_or_zero()))
        .register_fn("distance", |a: V3, b: V3| Vec3::from(a).distance(Vec3::from(b)))
        .register_fn("to_string", |a: &mut V3| format!("({:.2}, {:.2}, {:.2})", a.x, a.y, a.z))
        .register_fn("to_debug", |a: &mut V3| format!("vec3({:.2}, {:.2}, {:.2})", a.x, a.y, a.z));

    // Objects.
    e.register_type_with_name::<Obj>("Object");
    macro_rules! oget {
        ($f:ident, $default:expr) => {
            |o: &mut Obj| o.w.borrow_mut().obj(o.uid).map(|s| s.$f.clone()).unwrap_or($default)
        };
    }
    e.register_get("name", oget!(name, String::new()));
    e.register_get("exists", |o: &mut Obj| o.w.borrow_mut().obj(o.uid).is_some());
    e.register_get_set("pos", |o: &mut Obj| V3::from(o.w.borrow_mut().obj(o.uid).map_or(Vec3::ZERO, |s| s.pos)), |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.pos = v.into();
            s.dirty = true;
        }
    });
    e.register_get_set("rot", |o: &mut Obj| V3::from(o.w.borrow_mut().obj(o.uid).map_or(Vec3::ZERO, |s| s.rot)), |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.rot = v.into();
            s.dirty = true;
        }
    });
    e.register_get_set("scale", |o: &mut Obj| V3::from(o.w.borrow_mut().obj(o.uid).map_or(Vec3::ONE, |s| s.scale)), |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.scale = v.into();
            s.dirty = true;
        }
    });
    e.register_get_set("color", |o: &mut Obj| V3::from(o.w.borrow_mut().obj(o.uid).map_or(Vec3::ONE, |s| s.color)), |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.color = Vec3::from(v).clamp(Vec3::ZERO, Vec3::ONE);
            s.dirty = true;
        }
    });
    e.register_fn("set_color", |o: &mut Obj, hex: &str| {
        let h = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xffffff);
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.color = vec3(((h >> 16) & 255) as f32, ((h >> 8) & 255) as f32, (h & 255) as f32) / 255.0;
            s.dirty = true;
        }
    });
    e.register_get_set("visible", |o: &mut Obj| o.w.borrow_mut().obj(o.uid).map_or(false, |s| s.visible), |o: &mut Obj, v: bool| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.visible = v;
            s.dirty = true;
        }
    });
    e.register_get_set("velocity", |o: &mut Obj| V3::from(o.w.borrow_mut().obj(o.uid).map_or(Vec3::ZERO, |s| s.vel)), |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.vel = v.into();
            s.vel_dirty = true;
        }
    });
    e.register_fn("move", |o: &mut Obj, x: f32, y: f32, z: f32| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.pos += vec3(x, y, z);
            s.dirty = true;
        }
    });
    e.register_fn("move", |o: &mut Obj, v: V3| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.pos += Vec3::from(v);
            s.dirty = true;
        }
    });
    e.register_fn("rotate", |o: &mut Obj, x: f32, y: f32, z: f32| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.rot += vec3(x, y, z);
            s.dirty = true;
        }
    });
    e.register_fn("push", |o: &mut Obj, x: f32, y: f32, z: f32| {
        if let Some(s) = o.w.borrow_mut().obj(o.uid) {
            s.vel += vec3(x, y, z);
            s.vel_dirty = true;
        }
    });
    e.register_fn("destroy", |o: &mut Obj| {
        o.w.borrow_mut().cmds.push(Cmd::Destroy(o.uid));
    });
    e.register_fn("to_string", |o: &mut Obj| format!("Object({})", o.w.borrow_mut().obj(o.uid).map(|s| s.name.clone()).unwrap_or_default()));
    // Custom values (this.count etc.) through the indexer (also used for unknown properties).
    e.register_indexer_get_set(
        |o: &mut Obj, k: &str| -> Dynamic { o.w.borrow().vars.get(&o.uid).and_then(|m| m.get(k).cloned()).unwrap_or(Dynamic::UNIT) },
        |o: &mut Obj, k: &str, v: Dynamic| {
            o.w.borrow_mut().vars.entry(o.uid).or_default().insert(k.into(), v);
        },
    );

    // Players.
    e.register_type_with_name::<Plr>("Player");
    e.register_get("name", |p: &mut Plr| p.w.borrow_mut().player(p.id).map(|s| s.name.clone()).unwrap_or_default());
    e.register_get("id", |p: &mut Plr| p.id as i32);
    e.register_get_set("pos", |p: &mut Plr| V3::from(p.w.borrow_mut().player(p.id).map_or(Vec3::ZERO, |s| s.pos)), |p: &mut Plr, v: V3| {
        if let Some(s) = p.w.borrow_mut().player(p.id) {
            s.pos = v.into();
            s.dirty = true;
        }
    });
    e.register_get_set("velocity", |p: &mut Plr| V3::from(p.w.borrow_mut().player(p.id).map_or(Vec3::ZERO, |s| s.vel)), |p: &mut Plr, v: V3| {
        if let Some(s) = p.w.borrow_mut().player(p.id) {
            s.vel = v.into();
            s.dirty = true;
        }
    });
    e.register_get_set("score", |p: &mut Plr| p.w.borrow_mut().player(p.id).map_or(0, |s| s.score), |p: &mut Plr, v: i32| {
        if let Some(s) = p.w.borrow_mut().player(p.id) {
            s.score = v;
            s.dirty = true;
        }
    });
    e.register_fn("kill", |p: &mut Plr| p.w.borrow_mut().cmds.push(Cmd::Kill(p.id)));
    e.register_fn("win", |p: &mut Plr| p.w.borrow_mut().cmds.push(Cmd::Win(p.id)));
    e.register_fn("to_string", |p: &mut Plr| p.w.borrow_mut().player(p.id).map(|s| s.name.clone()).unwrap_or_default());

    // Globals.
    let ww = w.clone();
    e.register_fn("find", move |name: &str| -> Obj {
        let uid = ww.borrow().objs.iter().find(|o| o.name == name).map_or(0, |o| o.uid);
        Obj { uid, w: ww.clone() }
    });
    let ww = w.clone();
    e.register_fn("find_all", move |prefix: &str| -> rhai::Array {
        ww.borrow().objs.iter().filter(|o| o.name.starts_with(prefix)).map(|o| Dynamic::from(Obj { uid: o.uid, w: ww.clone() })).collect()
    });
    let ww = w.clone();
    e.register_fn("players", move || -> rhai::Array { ww.borrow().players.iter().map(|p| Dynamic::from(Plr { id: p.id, w: ww.clone() })).collect() });
    let ww = w.clone();
    e.register_fn("spawn_part", move |what: &str, at: V3| -> Obj {
        let uid = next_id();
        let mut wb = ww.borrow_mut();
        wb.objs.push(OState { uid, name: what.to_string(), pos: at.into(), rot: Vec3::ZERO, scale: Vec3::ONE, color: Vec3::ONE, visible: true, vel: Vec3::ZERO, dirty: false, vel_dirty: false });
        wb.cmds.push(Cmd::Spawn { uid, what: what.to_string(), at: at.into() });
        Obj { uid, w: ww.clone() }
    });
    let ww = w.clone();
    e.register_fn("message", move |t: &str| ww.borrow_mut().cmds.push(Cmd::Banner(t.to_string(), 2.5)));
    let ww = w.clone();
    e.register_fn("message", move |t: &str, secs: f32| ww.borrow_mut().cmds.push(Cmd::Banner(t.to_string(), secs)));
    let ww = w.clone();
    e.register_fn("chat", move |t: &str| ww.borrow_mut().cmds.push(Cmd::Chat(t.to_string())));
    let ww = w.clone();
    e.register_fn("sound", move |n: &str| ww.borrow_mut().cmds.push(Cmd::Sound(sound_by_name(n))));
    let ww = w.clone();
    e.register_fn("vfx", move |n: &str, at: V3| ww.borrow_mut().cmds.push(Cmd::Fx(fx_by_name(n), at.into())));
    let ww = w.clone();
    e.register_fn("explode", move |at: V3| ww.borrow_mut().cmds.push(Cmd::Fx(ImpactFx::Explosion, at.into())));
    let ww = w.clone();
    e.register_fn("end_game", move |t: &str| ww.borrow_mut().cmds.push(Cmd::Over(t.to_string())));
    let ww = w.clone();
    e.register_fn("time", move || ww.borrow().time);
    let ww = w.clone();
    e.register_fn("random", move || ww.borrow_mut().rand());
    let ww = w.clone();
    e.register_fn("random", move |a: f32, b: f32| {
        let r = ww.borrow_mut().rand();
        a + (b - a) * r
    });
    let ww = w.clone();
    e.register_fn("store", move |k: &str, v: Dynamic| {
        ww.borrow_mut().store.insert(k.into(), v);
    });
    let ww = w.clone();
    e.register_fn("load", move |k: &str| -> Dynamic { ww.borrow().store.get(k).cloned().unwrap_or(Dynamic::UNIT) });
    let ww = w.clone();
    e.on_print(move |s| ww.borrow_mut().cmds.push(Cmd::Log(s.to_string())));
    let ww = w.clone();
    e.on_debug(move |s, _, _| ww.borrow_mut().cmds.push(Cmd::Log(s.to_string())));
    e
}

/// Checks a script for syntax errors (the editor's Check button).
pub fn check(code: &str) -> Result<(), String> {
    let w: W = Rc::new(RefCell::new(World::default()));
    make_engine(&w).compile(code).map(|_| ()).map_err(|e| e.to_string())
}

impl Scripts {
    /// Compiles every Script behaviour in the scene.
    pub fn compile(objs: &[Object]) -> (Scripts, Vec<String>) {
        let world: W = Rc::new(RefCell::new(World { rng: 0x2545_f491, ..Default::default() }));
        let engine = make_engine(&world);
        let mut units = Vec::new();
        let mut errs = Vec::new();
        for o in objs {
            for b in &o.behaviors {
                if let Behavior::Script { code } = b {
                    match engine.compile(code) {
                        Ok(ast) => units.push(Unit { uid: o.uid, name: o.name.clone(), ast, broken: false }),
                        Err(e) => errs.push(format!("Script error in {}: {e}", o.name)),
                    }
                }
            }
        }
        (Scripts { engine, units, world }, errs)
    }

    pub fn count(&self) -> usize {
        self.units.len()
    }
}

fn has_fn(ast: &AST, name: &str, params: usize) -> bool {
    ast.iter_functions().any(|f| f.name == name && f.params.len() == params)
}

impl App {
    /// Runs script event handlers and applies what they changed.
    pub fn scripts_event(&mut self, ev: ScriptEv) {
        let Some(mut g) = self.game.take() else { return };
        let Some(mut sc) = g.scripts.take() else {
            self.game = Some(g);
            return;
        };
        if sc.units.is_empty() {
            g.scripts = Some(sc);
            self.game = Some(g);
            return;
        }
        // Snapshot the world for the scripts.
        {
            let mut w = sc.world.borrow_mut();
            w.time = g.time;
            w.objs = self
                .scene
                .objects
                .iter()
                .map(|o| {
                    let vel = self.phys.as_ref().and_then(|s| s.bodies.iter().find(|b| b.uid == o.uid)).map_or(Vec3::ZERO, |b| b.velocity());
                    OState { uid: o.uid, name: o.name.clone(), pos: o.pos, rot: o.rot, scale: o.scale, color: vec3(o.color.r, o.color.g, o.color.b), visible: o.visible, vel, dirty: false, vel_dirty: false }
                })
                .collect();
            w.players = g.players.iter().map(|p| PState { id: p.id, name: p.name.clone(), pos: p.pos, vel: p.vel, score: p.score, dirty: false }).collect();
        }
        let world = sc.world.clone();
        for u in sc.units.iter_mut() {
            if u.broken {
                continue;
            }
            let (fname, args): (&str, Vec<Dynamic>) = match &ev {
                ScriptEv::Start => ("start", vec![]),
                ScriptEv::Update(dt) => ("update", vec![Dynamic::from(*dt)]),
                ScriptEv::Touched { uid, player } if *uid == u.uid => ("touched", vec![Dynamic::from(Plr { id: *player, w: world.clone() })]),
                ScriptEv::Collected { uid, player } if *uid == u.uid => ("collected", vec![Dynamic::from(Plr { id: *player, w: world.clone() })]),
                _ => continue,
            };
            if matches!(ev, ScriptEv::Start) {
                // Top-level statements run once, before start().
                let mut scope = Scope::new();
                if let Err(e) = sc.engine.run_ast_with_scope(&mut scope, &u.ast) {
                    g.log(format!("Script error in {}: {e}", u.name));
                    u.broken = true;
                    continue;
                }
            }
            if !has_fn(&u.ast, fname, args.len()) {
                continue;
            }
            let mut this = Dynamic::from(Obj { uid: u.uid, w: world.clone() });
            let mut scope = Scope::new();
            let opts = CallFnOptions::new().eval_ast(false).rewind_scope(true).bind_this_ptr(&mut this);
            let r: Result<Dynamic, Box<EvalAltResult>> = sc.engine.call_fn_with_options(opts, &mut scope, &u.ast, fname, args);
            if let Err(e) = r {
                g.log(format!("Script error in {} ({fname}): {e}", u.name));
                // A failing update() would spam every frame: switch the script off.
                u.broken = true;
            }
        }
        // Apply changes.
        let (objs, players, cmds) = {
            let mut w = world.borrow_mut();
            (w.objs.clone(), w.players.clone(), std::mem::take(&mut w.cmds))
        };
        for s in objs.iter().filter(|s| s.dirty || s.vel_dirty) {
            let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == s.uid) else { continue };
            if s.dirty {
                let moved = o.pos != s.pos || o.rot != s.rot || o.scale != s.scale;
                o.pos = s.pos;
                o.rot = s.rot;
                o.scale = s.scale;
                o.visible = s.visible;
                o.color = Color::new(s.color.x, s.color.y, s.color.z, o.color.a);
                if let Some(b) = g.base.get_mut(&s.uid) {
                    // Scripts move animated objects' starting point.
                    if moved {
                        *b = (s.pos, s.rot);
                    }
                }
                if moved {
                    if let Some(sim) = self.phys.as_mut() {
                        // Teleport physics bodies: rebuilt at the new place next step.
                        if sim.bodies.iter().any(|b| b.uid == s.uid) {
                            sim.bodies.retain(|b| b.uid != s.uid);
                            o.sim = None;
                        }
                    }
                }
            }
            if s.vel_dirty {
                if let Some(b) = self.phys.as_mut().and_then(|sim| sim.bodies.iter_mut().find(|b| b.uid == s.uid)) {
                    let dv = s.vel - b.velocity();
                    for v in &mut b.v {
                        *v += dv;
                    }
                }
            }
        }
        for ps in players.iter().filter(|p| p.dirty) {
            if let Some(p) = g.players.iter_mut().find(|p| p.id == ps.id) {
                p.score = ps.score;
                if p.pos.distance(ps.pos) > 1e-4 {
                    p.pos = ps.pos;
                }
                p.vel = ps.vel;
                if ps.vel.z > 0.5 {
                    p.grounded = false;
                }
            }
        }
        let mut spawned = Vec::new();
        for c in cmds {
            match c {
                Cmd::Spawn { uid, what, at } => spawned.push((uid, what, at)),
                Cmd::Destroy(uid) => {
                    if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) {
                        o.visible = false;
                    }
                    if let Some(sim) = self.phys.as_mut() {
                        sim.bodies.retain(|b| b.uid != uid);
                    }
                }
                Cmd::Sound(s) => self.game_sound(&mut g, s, Vec3::ZERO),
                Cmd::Fx(k, at) => self.game_fx(&mut g, k, at),
                Cmd::Banner(t, secs) => g.banner(t, secs),
                Cmd::Chat(t) => self.net_system_chat(&t),
                Cmd::Win(id) => self.game_win(&mut g, id),
                Cmd::Kill(id) => {
                    if g.players.iter().any(|p| p.id == id && p.local) {
                        self.game_kill(&mut g, id, true);
                    } else {
                        self.net_kill_player(id);
                    }
                }
                Cmd::Over(t) => {
                    g.over = Some(t.clone());
                    g.events.push(GameEvent::Over { text: t });
                }
                Cmd::Log(t) => g.log(t),
            }
        }
        for (uid, what, at) in spawned {
            if let Some(mut o) = crate::script::spawn_object(&what, &self.scene, at) {
                o.uid = uid;
                g.spawned.push(uid);
                if o.behaviors.iter().any(|b| b.animates() || matches!(b, Behavior::Coin { .. })) {
                    g.base.insert(uid, (o.pos, o.rot));
                }
                self.scene.objects.push(o);
            } else {
                g.log(format!("spawn: unknown part \"{what}\""));
            }
        }
        g.scripts = Some(sc);
        self.game = Some(g);
    }
}

/// Builds an object for `spawn_part("name", pos)`: a game part, a physics part or a primitive.
pub fn spawn_object(what: &str, scene: &crate::scene::Scene, at: Vec3) -> Option<Object> {
    let key = what.to_ascii_lowercase().replace([' ', '_', '-'], "");
    if let Some(gp) = crate::game::GamePart::ALL.iter().find(|p| p.label().to_ascii_lowercase().replace(' ', "") == key) {
        return Some(gp.make(scene.unique_name(gp.label()), at));
    }
    if let Some(p) = crate::physics::Part::from_name(what) {
        return Some(p.make(scene.unique_name(p.label()), at));
    }
    if let Some(k) = crate::scene::Kind::from_name(what) {
        if k.is_mesh() {
            let mut o = Object::new(scene.unique_name(k.label()), k);
            o.pos = at;
            return Some(o);
        }
    }
    // Copy an existing object by name.
    scene.objects.iter().find(|o| o.name == what).map(|src| {
        let mut o = src.clone();
        o.name = scene.unique_name(&src.name);
        o.pos = at;
        o.visible = true;
        o.selected = false;
        o.touch();
        o
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_compile() {
        for (name, code) in TEMPLATES {
            check(code).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        assert!(check("fn update(dt) { this.x += ; }").is_err());
    }

    #[test]
    fn script_moves_object_and_keeps_state() {
        let w: W = Rc::new(RefCell::new(World { rng: 7, ..Default::default() }));
        w.borrow_mut().objs.push(OState { uid: 5, name: "Box".into(), pos: Vec3::ZERO, rot: Vec3::ZERO, scale: Vec3::ONE, color: Vec3::ONE, visible: true, vel: Vec3::ZERO, dirty: false, vel_dirty: false });
        let e = make_engine(&w);
        let ast = e.compile("fn start() { this.n = 0; } fn update(dt) { this.n += 1; this.move(1.0, 0.0, 0.0); if this.n == 2 { message(\"two \" + this.name); } }").unwrap();
        let call = |f: &str, args: Vec<Dynamic>| {
            let mut this = Dynamic::from(Obj { uid: 5, w: w.clone() });
            let mut scope = Scope::new();
            let opts = CallFnOptions::new().eval_ast(false).bind_this_ptr(&mut this);
            e.call_fn_with_options::<Dynamic>(opts, &mut scope, &ast, f, args).unwrap();
        };
        call("start", vec![]);
        call("update", vec![Dynamic::from(0.016f32)]);
        call("update", vec![Dynamic::from(0.016f32)]);
        let wb = w.borrow();
        assert_eq!(wb.objs[0].pos, vec3(2.0, 0.0, 0.0));
        assert!(matches!(&wb.cmds[0], Cmd::Banner(t, _) if t == "two Box"));
    }
}
