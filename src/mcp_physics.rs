//! MCP actions for physics: `physics`, `add_part`, `simulate`, `play_sound`.

use crate::app::App;
use crate::physics::{BodyType, Collision, ImpactFx, Part, Physics, Sound, TrailFx};
use macroquad::prelude::*;
use serde_json::{json, Value};

fn v3j(v: Vec3) -> Value {
    let r = |x: f32| (x as f64 * 1000.0).round() / 1000.0;
    json!([r(v.x), r(v.y), r(v.z)])
}

fn vec3_arg(c: &Value, k: &str) -> Result<Option<Vec3>, String> {
    match c.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            if let Some(f) = v.as_f64() {
                return Ok(Some(Vec3::splat(f as f32)));
            }
            let a = v.as_array().ok_or_else(|| format!("{k}: expected [x,y,z]"))?;
            if a.len() != 3 {
                return Err(format!("{k}: expected 3 numbers"));
            }
            let f = |i: usize| a[i].as_f64().map(|x| x as f32).ok_or_else(|| format!("{k}: expected numbers"));
            Ok(Some(vec3(f(0)?, f(1)?, f(2)?)))
        }
    }
}

fn f32_arg(c: &Value, k: &str) -> Option<f32> {
    c.get(k).and_then(|v| v.as_f64()).map(|v| v as f32)
}

fn enum_arg<T: Copy>(c: &Value, k: &str, parse: fn(&str) -> Option<T>, names: fn() -> String) -> Result<Option<T>, String> {
    match c.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(false)) => Ok(parse("none")),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| format!("{k}: expected a string ({})", names()))?;
            parse(s).map(Some).ok_or_else(|| format!("unknown {k} \"{s}\" ({})", names()))
        }
    }
}

/// Applies the physics fields of a JSON object onto `p`.
pub fn apply_physics_json(p: &mut Physics, c: &Value) -> Result<(), String> {
    if let Some(preset) = c.get("preset").and_then(|v| v.as_str()) {
        *p = Physics::preset(preset).ok_or_else(|| format!("unknown preset \"{preset}\" (part, ball, jelly, squishy_ball, metal, bomb, fireball, anchored)"))?;
    }
    if let Some(b) = c.get("anchored").and_then(|v| v.as_bool()) {
        p.anchored = b;
    }
    if let Some(b) = c.get("unanchored").and_then(|v| v.as_bool()) {
        p.anchored = !b;
    }
    if let Some(v) = enum_arg(c, "body", BodyType::from_name, BodyType::names)? {
        p.body = v;
    }
    if let Some(b) = c.get("squishy").and_then(|v| v.as_bool()) {
        p.body = if b { BodyType::Squishy } else { BodyType::Rigid };
    }
    if let Some(v) = enum_arg(c, "collision", Collision::from_name, Collision::names)? {
        p.collision = v;
    }
    if let Some(v) = f32_arg(c, "mass") {
        p.mass = v.clamp(0.01, 10000.0);
    }
    if let Some(v) = f32_arg(c, "bounciness").or_else(|| f32_arg(c, "restitution")) {
        p.bounciness = v.clamp(0.0, 1.0);
    }
    if let Some(v) = f32_arg(c, "friction") {
        p.friction = v.clamp(0.0, 1.5);
    }
    if let Some(v) = f32_arg(c, "squishiness").or_else(|| f32_arg(c, "softness")) {
        p.squishiness = v.clamp(0.0, 1.0);
    }
    if let Some(v) = f32_arg(c, "gravity_scale") {
        p.gravity_scale = v.clamp(-10.0, 10.0);
    }
    if let Some(v) = vec3_arg(c, "velocity")? {
        p.velocity = v;
    }
    if let Some(v) = vec3_arg(c, "spin")? {
        p.spin = v;
    }
    if let Some(v) = enum_arg(c, "impact_fx", ImpactFx::from_name, ImpactFx::names)? {
        p.impact_fx = v;
    }
    if let Some(v) = enum_arg(c, "trail_fx", TrailFx::from_name, TrailFx::names)? {
        p.trail_fx = v;
    }
    if let Some(v) = enum_arg(c, "sound", Sound::from_name, Sound::names)? {
        p.sound = v;
    }
    if let Some(b) = c.get("explode").and_then(|v| v.as_bool()) {
        p.explode = b;
    }
    Ok(())
}

fn r3(x: f32) -> f64 {
    (x as f64 * 1000.0).round() / 1000.0
}

pub fn physics_json(p: &Physics) -> Value {
    json!({
        "anchored": p.anchored,
        "body": p.body.label().to_ascii_lowercase(),
        "collision": p.collision.label().to_ascii_lowercase(),
        "mass": r3(p.mass),
        "bounciness": r3(p.bounciness),
        "friction": r3(p.friction),
        "squishiness": r3(p.squishiness),
        "gravity_scale": r3(p.gravity_scale),
        "velocity": v3j(p.velocity),
        "spin": v3j(p.spin),
        "impact_fx": p.impact_fx.label().to_ascii_lowercase(),
        "trail_fx": p.trail_fx.label().to_ascii_lowercase(),
        "sound": p.sound.label().to_ascii_lowercase(),
        "explode": p.explode,
    })
}

impl App {
    pub(crate) fn mcp_targets(&self, c: &Value) -> Result<Vec<usize>, String> {
        if let Some(a) = c.get("names").and_then(|n| n.as_array()) {
            return a
                .iter()
                .filter_map(|v| v.as_str())
                .map(|n| self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\"")))
                .collect();
        }
        match c.get("name").and_then(|v| v.as_str()) {
            Some(n) => Ok(vec![self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?]),
            None => Ok(vec![self.scene.active.filter(|&a| a < self.scene.objects.len()).ok_or("no name given and no active object")?]),
        }
    }

    pub fn phys_world_json(&self) -> Value {
        let w = &self.phys_world;
        json!({"gravity": r3(w.gravity), "floor": w.floor, "speed": r3(w.speed), "sound": w.sound, "volume": r3(w.volume), "vfx": w.vfx})
    }

    fn apply_world_json(&mut self, c: &Value) {
        let w = &mut self.phys_world;
        if let Some(v) = f32_arg(c, "gravity") {
            w.gravity = v.clamp(0.0, 100.0);
        }
        if let Some(b) = c.get("floor").and_then(|v| v.as_bool()) {
            w.floor = b;
        }
        if let Some(v) = f32_arg(c, "speed") {
            w.speed = v.clamp(0.05, 4.0);
        }
        if let Some(b) = c.get("sound").and_then(|v| v.as_bool()) {
            w.sound = b;
        }
        if let Some(v) = f32_arg(c, "volume") {
            w.volume = v.clamp(0.0, 1.0);
        }
        if let Some(b) = c.get("vfx").and_then(|v| v.as_bool()) {
            w.vfx = b;
        }
    }

    /// `physics`: set (or remove) physics on objects, and/or the physics world.
    pub fn mcp_physics(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        if let Some(w) = c.get("world") {
            self.apply_world_json(w);
            if c.get("name").is_none() && c.get("names").is_none() && c.as_object().map_or(0, |m| m.len()) <= 2 {
                return Ok(json!({"world": self.phys_world_json()}));
            }
        }
        let idx = self.mcp_targets(c)?;
        if let Some(&bad) = idx.iter().find(|&&i| !self.scene.objects[i].kind.is_mesh()) {
            return Err(format!("\"{}\" is not a mesh object", self.scene.objects[bad].name));
        }
        if undo {
            self.push_undo();
        }
        let remove = c.get("remove").and_then(|v| v.as_bool()).unwrap_or(false) || c.get("enabled").and_then(|v| v.as_bool()) == Some(false);
        let mut out = Vec::new();
        for &i in &idx {
            if remove {
                self.scene.objects[i].physics = None;
                self.scene.objects[i].sim = None;
                out.push(json!({"name": self.scene.objects[i].name, "physics": null}));
                continue;
            }
            let mut p = self.scene.objects[i].physics.clone().unwrap_or_default();
            apply_physics_json(&mut p, c)?;
            out.push(json!({"name": self.scene.objects[i].name, "physics": physics_json(&p)}));
            self.scene.objects[i].physics = Some(p);
        }
        Ok(json!({"objects": out, "world": self.phys_world_json(), "hint": "simulate op=step seconds=N runs the playtest and reports where things land"}))
    }

    /// `add_part`: a ready-made physics part.
    pub fn mcp_add_part(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let kind = c.get("part").or_else(|| c.get("preset")).and_then(|v| v.as_str()).unwrap_or("part");
        let part = Part::from_name(kind).ok_or_else(|| format!("unknown part \"{kind}\" ({})", Part::names()))?;
        if undo {
            self.push_undo();
        }
        let base = c.get("name").and_then(|v| v.as_str()).unwrap_or(part.label());
        let name = self.scene.unique_name(base);
        let at = vec3_arg(c, "location")?.unwrap_or(vec3(0.0, 0.0, 3.0));
        let mut o = part.make(name, at);
        if let Some(l) = vec3_arg(c, "location")? {
            o.pos = l;
        }
        if let Some(r) = vec3_arg(c, "rotation")? {
            o.rot = r;
        }
        if let Some(s) = vec3_arg(c, "scale")? {
            o.scale = s;
        }
        if let Some(p) = o.physics.as_mut() {
            apply_physics_json(p, c)?;
        }
        o.touch();
        self.scene.deselect_all();
        o.selected = true;
        let name = o.name.clone();
        let phys = o.physics.as_ref().map(physics_json);
        self.scene.objects.push(o);
        self.scene.active = Some(self.scene.objects.len() - 1);
        Ok(json!({"created": name, "part": part.label(), "physics": phys}))
    }

    fn sim_json(&self) -> Value {
        let Some(sim) = &self.phys else {
            return json!({"playing": false, "world": self.phys_world_json()});
        };
        let bodies: Vec<Value> = sim
            .bodies
            .iter()
            .filter_map(|b| {
                let o = self.scene.objects.iter().find(|o| o.uid == b.uid)?;
                let v = b.velocity();
                Some(json!({"name": o.name, "location": v3j(b.c), "rotation": v3j(o.rot), "velocity": v3j(v), "speed": r3(v.length()), "resting": v.length() < 0.05}))
            })
            .collect();
        let removed: Vec<String> = sim.removed.iter().filter_map(|u| self.scene.objects.iter().find(|o| o.uid == *u).map(|o| o.name.clone())).collect();
        let impacts: Vec<Value> = sim.log.iter().rev().take(20).map(|(n, s, t)| json!({"object": n, "speed": r3(*s), "time": r3(*t)})).collect();
        json!({
            "playing": true,
            "paused": sim.paused,
            "time": r3(sim.time),
            "bodies": bodies,
            "removed": removed,
            "recent_impacts": impacts,
            "particles": self.fx.count(),
            "world": self.phys_world_json(),
        })
    }

    /// `simulate`: play / stop / pause / resume / step the playtest.
    pub fn mcp_simulate(&mut self, c: &Value) -> Result<Value, String> {
        if let Some(w) = c.get("world") {
            self.apply_world_json(w);
        }
        let op = c.get("op").and_then(|v| v.as_str()).unwrap_or("step").to_ascii_lowercase();
        match op.as_str() {
            "play" | "start" => {
                self.phys_start();
                if let Some(s) = self.phys.as_mut() {
                    s.paused = false;
                }
            }
            "stop" | "reset" => {
                self.phys_stop();
                return Ok(json!({"playing": false, "stopped": true, "note": "every object is back where it started"}));
            }
            "pause" => {
                if let Some(s) = self.phys.as_mut() {
                    s.paused = true;
                }
            }
            "resume" => {
                if let Some(s) = self.phys.as_mut() {
                    s.paused = false;
                }
            }
            "step" | "run" => {
                let secs = f32_arg(c, "seconds").unwrap_or(2.0).clamp(0.0, 30.0);
                if self.phys.is_none() {
                    self.phys_start();
                }
                let frames = (secs * 60.0).round() as usize;
                for _ in 0..frames {
                    self.phys_advance(4, false);
                    self.fx_update(1.0 / 60.0);
                }
                if let Some(s) = self.phys.as_mut() {
                    s.paused = !c.get("keep_playing").and_then(|v| v.as_bool()).unwrap_or(false);
                }
            }
            "status" => {}
            _ => return Err(format!("unknown op \"{op}\" (play|stop|pause|resume|step|status)")),
        }
        Ok(self.sim_json())
    }

    pub fn mcp_play_sound(&mut self, c: &Value) -> Result<Value, String> {
        let n = c.get("sound").and_then(|v| v.as_str()).ok_or_else(|| format!("play_sound needs sound ({})", Sound::names()))?;
        let s = Sound::from_name(n).ok_or_else(|| format!("unknown sound \"{n}\" ({})", Sound::names()))?;
        let vol = f32_arg(c, "volume").unwrap_or(0.8);
        self.sounds_this_frame = 0;
        self.play_sound(s, vol);
        Ok(json!({"played": s.label(), "sounds_loaded": self.sounds.as_ref().map_or(0, |b| b.len())}))
    }
}

impl App {
    /// `sfx`: puts a sound on the timeline (a speaker object that plays at `frame`).
    pub fn mcp_sfx(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        use crate::scene::{Kind, Object};
        use crate::sfx::{clean_layers, preset_name, preset_names, Clip, Layer};
        let name = c.get("name").and_then(|v| v.as_str());
        let existing = name.and_then(|n| self.scene.find(n)).filter(|&i| self.scene.objects[i].sfx.is_some());
        let preset = c.get("preset").and_then(|v| v.as_str());
        let proper = match preset {
            Some(p) => Some(preset_name(p).ok_or_else(|| format!("sfx presets: {} — or pass \"layers\" to design a custom sound", preset_names().join(", ")))?),
            None => None,
        };
        let layers = match c.get("layers") {
            Some(v) if !v.is_null() => {
                let l: Vec<Layer> = serde_json::from_value(v.clone()).map_err(|e| format!("layers: {e}"))?;
                Some(clean_layers(l)?)
            }
            _ => None,
        };
        self.undo_point(undo);
        let mut clip = existing.and_then(|i| self.scene.objects[i].sfx.clone()).unwrap_or(Clip { preset: "Blip".into(), frame: self.frame, volume: 1.0, pitch: 1.0, looped: false, layers: None });
        if let Some(p) = proper {
            clip.preset = p.into();
            clip.layers = None;
        }
        if let Some(l) = layers {
            clip.layers = Some(l);
            clip.preset = c.get("sound_name").and_then(|v| v.as_str()).or(name).unwrap_or("Custom").into();
        }
        if let Some(f) = c.get("frame").and_then(|v| v.as_f64()) {
            clip.frame = (f as i32).max(0);
        }
        if let Some(v) = c.get("volume").and_then(|v| v.as_f64()) {
            clip.volume = (v as f32).clamp(0.0, 4.0);
        }
        if let Some(v) = c.get("pitch").and_then(|v| v.as_f64()) {
            clip.pitch = (v as f32).clamp(0.1, 4.0);
        }
        if let Some(v) = c.get("loop").and_then(|v| v.as_bool()) {
            clip.looped = v;
        }
        let dur = clip.duration();
        let i = match existing {
            Some(i) => i,
            None => {
                let n = self.scene.unique_name(name.unwrap_or(&format!("Sound {}", clip.preset)));
                let mut o = Object::new(n, Kind::Empty);
                o.scale = Vec3::splat(0.4);
                o.color = Color::from_rgba(255, 196, 64, 255);
                self.scene.objects.push(o);
                self.scene.objects.len() - 1
            }
        };
        if let Some(p) = vec3_arg(c, "location")? {
            self.scene.objects[i].pos = p;
        }
        if let Some(p) = c.get("parent").and_then(|v| v.as_str()) {
            let pi = self.scene.find(p).ok_or_else(|| format!("no object named \"{p}\""))?;
            self.scene.set_parent(i, Some(pi))?;
        }
        let frame = clip.frame;
        let preset = clip.preset.clone();
        self.scene.objects[i].sfx = Some(clip);
        let end = frame + (dur * self.fps).ceil() as i32;
        if end > self.frame_end && end < 3600 {
            self.frame_end = end;
        }
        Ok(json!({"name": self.scene.objects[i].name, "sound": preset, "frame": frame, "duration": ((dur as f64) * 100.0).round() / 100.0, "location": v3j(self.scene.objects[i].pos)}))
    }
}
