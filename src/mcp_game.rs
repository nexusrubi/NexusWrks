//! MCP actions for the game maker and multiplayer: `behavior`, `script`, `game`,
//! `add_game_part`, `new_game`, `team`, `discord`.

use crate::app::App;
use crate::game::{Behavior, GamePart, GameSettings};
use macroquad::prelude::*;
use serde_json::{json, Value};

fn s<'a>(c: &'a Value, k: &str) -> Option<&'a str> {
    c.get(k).and_then(|v| v.as_str())
}

fn v3(c: &Value, k: &str) -> Option<Vec3> {
    let a = c.get(k)?.as_array()?;
    Some(vec3(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32))
}

fn r3(v: Vec3) -> Value {
    let r = |x: f32| (x as f64 * 100.0).round() / 100.0;
    json!([r(v.x), r(v.y), r(v.z)])
}

impl App {
    /// Builds a behaviour from `{"type": .., params..}` (merging onto its defaults).
    fn behavior_from(c: &Value) -> Result<Behavior, String> {
        let t = s(c, "type").or_else(|| s(c, "behavior")).ok_or_else(|| format!("behavior needs \"type\" ({})", Behavior::keys()))?;
        let base = Behavior::from_key(t).ok_or_else(|| format!("unknown behavior \"{t}\" ({})", Behavior::keys()))?;
        let mut v = serde_json::to_value(&base).map_err(|e| e.to_string())?;
        if let (Some(m), Some(src)) = (v.as_object_mut(), c.as_object()) {
            for (k, val) in src {
                if !matches!(k.as_str(), "type" | "behavior" | "action" | "op" | "name" | "index") && m.contains_key(k) {
                    m.insert(k.clone(), val.clone());
                }
            }
        }
        serde_json::from_value(v).map_err(|e| format!("bad behavior parameters: {e}"))
    }

    pub fn mcp_behavior(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let op = s(c, "op").unwrap_or(if c.get("type").is_some() { "add" } else { "list" });
        let idx = self.mcp_targets(c)?;
        if op != "list" && undo {
            self.push_undo();
        }
        for &i in &idx {
            let o = &mut self.scene.objects[i];
            match op {
                "add" => {
                    let b = Self::behavior_from(c)?;
                    if let Behavior::Script { code } = &b {
                        crate::script::check(code)?;
                    }
                    o.behaviors.push(b);
                }
                "set" => {
                    let k = c.get("index").and_then(|v| v.as_u64()).map(|v| v as usize);
                    let b = Self::behavior_from(c)?;
                    let at = k.or_else(|| o.behaviors.iter().position(|x| x.key() == b.key())).ok_or("no such behavior on this object (use op=add)")?;
                    *o.behaviors.get_mut(at).ok_or("index out of range")? = b;
                }
                "remove" => {
                    if let Some(k) = c.get("index").and_then(|v| v.as_u64()) {
                        if (k as usize) < o.behaviors.len() {
                            o.behaviors.remove(k as usize);
                        }
                    } else if let Some(t) = s(c, "type") {
                        let key = Behavior::from_key(t).map(|b| b.key()).unwrap_or_default();
                        o.behaviors.retain(|b| b.key() != key);
                    } else {
                        o.behaviors.clear();
                    }
                }
                "list" => {}
                _ => return Err("op must be add, set, remove or list".into()),
            }
        }
        let out: Vec<Value> = idx.iter().map(|&i| json!({"name": self.scene.objects[i].name, "behaviors": self.scene.objects[i].behaviors})).collect();
        Ok(json!({"objects": out, "types": Behavior::keys()}))
    }

    pub fn mcp_script(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = *self.mcp_targets(c)?.first().ok_or("no object")?;
        if let Some(t) = s(c, "template") {
            let (_, src) = crate::script::TEMPLATES.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)).ok_or_else(|| format!("templates: {}", crate::script::TEMPLATES.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")))?;
            return self.mcp_script(&json!({"name": self.scene.objects[i].name, "code": src}), undo);
        }
        let Some(code) = s(c, "code") else {
            let codes: Vec<&String> = self.scene.objects[i].behaviors.iter().filter_map(|b| if let Behavior::Script { code } = b { Some(code) } else { None }).collect();
            return Ok(json!({"name": self.scene.objects[i].name, "scripts": codes, "templates": crate::script::TEMPLATES.iter().map(|t| t.0).collect::<Vec<_>>()}));
        };
        crate::script::check(code)?;
        if c.get("check_only").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(json!({"ok": true}));
        }
        if undo {
            self.push_undo();
        }
        let o = &mut self.scene.objects[i];
        match o.behaviors.iter_mut().find(|b| matches!(b, Behavior::Script { .. })) {
            Some(Behavior::Script { code: c2 }) => *c2 = code.to_string(),
            _ => o.behaviors.push(Behavior::Script { code: code.to_string() }),
        }
        Ok(json!({"name": o.name, "ok": true, "hint": "game op=play then op=step seconds=N to test it"}))
    }

    fn game_status(&self) -> Value {
        match &self.game {
            None => json!({"playing": false, "settings": self.game_settings}),
            Some(g) => json!({
                "playing": true,
                "time": (g.time * 100.0).round() / 100.0,
                "over": g.over,
                "banner": g.banner.as_ref().map(|b| b.0.clone()),
                "players": g.players.iter().map(|p| json!({"id": p.id, "name": p.name, "pos": r3(p.pos), "score": p.score, "grounded": p.grounded, "won": p.won, "dead": p.dead > 0.0})).collect::<Vec<_>>(),
                "log": g.log.iter().rev().take(20).rev().collect::<Vec<_>>(),
            }),
        }
    }

    pub fn mcp_game(&mut self, c: &Value) -> Result<Value, String> {
        if let Some(st) = c.get("settings") {
            let mut v = serde_json::to_value(&self.game_settings).map_err(|e| e.to_string())?;
            if let (Some(m), Some(src)) = (v.as_object_mut(), st.as_object()) {
                for (k, val) in src {
                    m.insert(k.clone(), val.clone());
                }
            }
            self.game_settings = serde_json::from_value::<GameSettings>(v).map_err(|e| format!("bad settings: {e}"))?;
        }
        match s(c, "op").unwrap_or("status") {
            "play" | "start" => self.game_start(false),
            "stop" => self.game_stop(true),
            "restart" => self.game_restart(),
            "step" => {
                if self.game.is_none() {
                    self.game_start(false);
                }
                let secs = c.get("seconds").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 60.0) as f32;
                let mv = c.get("move").and_then(|v| v.as_array()).map(|a| vec2(a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32, a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32)).unwrap_or(Vec2::ZERO);
                let jump = c.get("jump").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(g) = self.game.as_mut() {
                    g.auto_input = Some((mv, jump));
                }
                let dt = 1.0 / 60.0;
                let n = (secs / dt).round() as usize;
                for _ in 0..n {
                    if self.game.is_none() {
                        break;
                    }
                    self.game_frame(dt);
                }
                if let Some(g) = self.game.as_mut() {
                    g.auto_input = None;
                }
            }
            "status" => {}
            o => return Err(format!("unknown op \"{o}\" (play, stop, restart, step, status)")),
        }
        Ok(self.game_status())
    }

    pub fn mcp_add_game_part(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let k = s(c, "part").or_else(|| s(c, "type")).unwrap_or("coin");
        let k = match k.to_ascii_lowercase().as_str() {
            "portal" => "magic portal",
            "spawn" => "spawn point",
            "kill" | "lava" => "kill brick",
            "platform" | "mover" => "moving platform",
            _ => k,
        };
        let part = GamePart::from_name(k).ok_or_else(|| format!("unknown game part \"{k}\" ({})", GamePart::names()))?;
        if undo {
            self.push_undo();
        }
        let at = v3(c, "location").unwrap_or(vec3(0.0, 0.0, 1.0));
        let name = self.scene.unique_name(s(c, "name").unwrap_or(part.label()));
        let mut o = part.make(name, at);
        if let Some(r) = v3(c, "rotation") {
            o.rot = r;
        }
        if let Some(sc) = v3(c, "scale") {
            o.scale = sc;
        }
        o.touch();
        self.scene.deselect_all();
        o.selected = true;
        let out = json!({"created": o.name, "behaviors": o.behaviors});
        self.scene.objects.push(o);
        self.scene.active = Some(self.scene.objects.len() - 1);
        Ok(out)
    }

    pub fn mcp_team(&mut self, c: &Value) -> Result<Value, String> {
        if let Some(n) = s(c, "player_name") {
            self.player_name = n.chars().take(24).collect();
        }
        match s(c, "op").unwrap_or("status") {
            "host" => {
                let relay = s(c, "relay").map(|r| r.to_string());
                self.net_host(relay)?;
            }
            "join" => self.net_join(s(c, "code").ok_or("join needs \"code\"")?),
            "leave" => self.net_leave(),
            "chat" => self.net_chat(s(c, "text").ok_or("chat needs \"text\"")?),
            "status" | "invite" => {}
            o => return Err(format!("unknown op \"{o}\" (host, join, leave, chat, status)")),
        }
        Ok(match &self.net {
            None => json!({"connected": false}),
            Some(n) => json!({
                "connected": true,
                "role": if n.role == crate::net::Role::Host { "host" } else { "client" },
                "ready": n.ready,
                "status": n.status,
                "invite": n.invite,
                "my_id": n.my_id,
                "peers": n.peers.iter().map(|p| json!({"id": p.id, "name": p.name, "discord": p.discord})).collect::<Vec<_>>(),
                "chat": n.chat.iter().rev().take(10).rev().map(|l| format!("{}: {}", l.from, l.text)).collect::<Vec<_>>(),
                "discord_invite": self.discord_invite_text(),
            }),
        })
    }

    pub fn mcp_discord(&mut self, c: &Value) -> Result<Value, String> {
        if let Some(w) = s(c, "webhook") {
            self.discord_webhook = w.trim().to_string();
            self.save_prefs();
        }
        let text = match s(c, "text") {
            Some(t) => t.to_string(),
            None if self.net.is_some() => self.discord_invite_text(),
            None => return Err("give \"text\", or host a multiplayer game first to post its invite".into()),
        };
        if self.discord_webhook.is_empty() {
            return Err("no Discord webhook set (pass \"webhook\")".into());
        }
        self.discord_post(text.clone());
        Ok(json!({"posting": text}))
    }

    pub fn mcp_new_game(&mut self, undo: bool) -> Result<Value, String> {
        if undo {
            self.push_undo();
        }
        self.load_game_template();
        Ok(json!({"loaded": "Lava Obby", "objects": self.scene.objects.len(), "hint": "game op=play / op=step to try it"}))
    }
}

