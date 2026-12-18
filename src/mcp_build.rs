//! MCP actions for whole builds: `build` (houses with interiors, rooms,
//! furniture, props from `blueprints`) and `group` (move/turn/copy/delete a build).

use crate::app::App;
use crate::blueprints;
use crate::scene::next_id;
use macroquad::prelude::*;
use serde_json::{json, Value};

fn r3(v: Vec3) -> Value {
    let r = |x: f32| (x as f64 * 100.0).round() / 100.0;
    json!([r(v.x), r(v.y), r(v.z)])
}

fn v3(c: &Value, k: &str) -> Result<Option<Vec3>, String> {
    match c.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let a = v.as_array().ok_or_else(|| format!("{k}: expected [x,y,z]"))?;
            let f = |i: usize| a.get(i).and_then(|x| x.as_f64()).map(|x| x as f32).ok_or_else(|| format!("{k}: expected 3 numbers"));
            Ok(Some(vec3(f(0)?, f(1)?, f(2)?)))
        }
    }
}

fn num(c: &Value, k: &str) -> Option<f32> {
    c.get(k).and_then(|v| v.as_f64()).map(|v| v as f32)
}

impl App {
    /// Indices of the parts of a build group ("House" matches "House/...").
    pub fn group_parts(&self, g: &str) -> Vec<usize> {
        let g = g.trim_end_matches('/');
        // "House" matches its parts; "House/Roof" any part name starting with that.
        let pre = if g.contains('/') { g.to_string() } else { format!("{g}/") };
        self.scene.objects.iter().enumerate().filter(|(_, o)| o.name.starts_with(&pre)).map(|(i, _)| i).collect()
    }

    fn bounds_of(&self, idx: &[usize]) -> Option<(Vec3, Vec3)> {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for &i in idx {
            let (a, b) = self.world_bounds(i).unwrap_or((self.scene.objects[i].pos, self.scene.objects[i].pos));
            lo = lo.min(a);
            hi = hi.max(b);
        }
        (lo.x <= hi.x).then_some((lo, hi))
    }

    /// Build groups in the scene: name, part count, bottom centre and size.
    pub fn groups_json(&self) -> Vec<Value> {
        let mut names: Vec<String> = Vec::new();
        for o in &self.scene.objects {
            if let Some((g, _)) = o.name.split_once('/') {
                if !names.iter().any(|n| n == g) {
                    names.push(g.to_string());
                }
            }
        }
        names
            .iter()
            .map(|g| {
                let idx = self.group_parts(g);
                let (lo, hi) = self.bounds_of(&idx).unwrap_or((Vec3::ZERO, Vec3::ZERO));
                let mut rooms: Vec<String> = Vec::new();
                for &i in &idx {
                    let n = &self.scene.objects[i].name;
                    let mut it = n.split('/');
                    it.next();
                    if let (Some(r), Some(_)) = (it.next(), it.next()) {
                        if !rooms.iter().any(|x| x == r) {
                            rooms.push(r.to_string());
                        }
                    }
                }
                json!({"name": g, "parts": idx.len(), "location": r3(vec3((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z)), "size": r3(hi - lo), "contains": rooms})
            })
            .collect()
    }

    pub fn mcp_build(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let what = ["what", "build", "blueprint", "preset", "type", "kind", "model"].iter().find_map(|k| c.get(*k).and_then(|v| v.as_str())).ok_or_else(|| format!("build needs what. Builds: {}", blueprints::CATALOG))?;
        // One-piece generated meshes: "Mesh Rock", "crystal", "sword"... (also
        // through the RuBlender relay's prefab action).
        let wants_mesh = what.to_ascii_lowercase().starts_with("mesh") || c.get("params").and_then(|p| p.get("single_mesh")).and_then(|v| v.as_bool()) == Some(true);
        if crate::meshgen::kind_of(what).is_some() && (wants_mesh || !blueprints::exists(what)) {
            let mut g = c.clone();
            g["type"] = json!(what);
            if let Some(m) = g.as_object_mut() {
                m.remove("what");
                m.remove("preset");
            }
            return self.mcp_generate_mesh_pub(&g, undo);
        }
        if !blueprints::exists(what) {
            // Game parts (campfire, torch, coin...) also come as prefabs.
            if c.get("action").and_then(|v| v.as_str()) == Some("prefab") {
                let mut g = c.clone();
                g["part"] = json!(what.to_ascii_lowercase());
                if let Ok(r) = self.mcp_add_game_part(&g, undo) {
                    return Ok(r);
                }
            }
            return Err(format!("no build called \"{what}\". Builds: {}. For anything else combine create shapes ({}), or several builds.", blueprints::CATALOG, crate::shapes::NAMES));
        }
        // Parameters may sit at the top level or inside params.
        let mut p = c.clone();
        if let (Some(m), Some(extra)) = (p.as_object_mut(), c.get("params").and_then(|v| v.as_object())) {
            for (k, v) in extra {
                m.insert(k.clone(), v.clone());
            }
        }
        let yaw = num(&p, "yaw").or_else(|| p.get("rotation").and_then(|r| r.as_array()).and_then(|a| a.get(2)).and_then(|v| v.as_f64()).map(|v| v as f32)).unwrap_or(0.0);
        let loc = v3(&p, "location")?.or(v3(&p, "position")?);
        let mut parts = blueprints::build(what, &p, Vec3::ZERO, yaw)?;
        // Without a location, stand it beside what is already there.
        let org = match loc {
            Some(l) => l,
            None => {
                let all: Vec<usize> = (0..self.scene.objects.len()).filter(|&i| self.world_bounds(i).map_or(false, |(a, b)| (b - a).max_element() < 80.0 && b.z > 0.05)).collect();
                match self.bounds_of(&all) {
                    Some((_, hi)) if !all.is_empty() => {
                        let mut lo = f32::MAX;
                        for pt in &parts {
                            lo = lo.min(pt.pos.x - pt.size.x.max(pt.size.y) / 2.0);
                        }
                        vec3(hi.x + 2.0 - lo.min(0.0), 0.0, 0.0)
                    }
                    _ => Vec3::ZERO,
                }
            }
        };
        for pt in &mut parts {
            pt.pos += org;
        }
        let base = p.get("name").and_then(|v| v.as_str()).map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| {
            // Rooms are named after their type ("Kitchen").
            let t = if blueprints::label(what) == "Room" { p.get("type").and_then(|v| v.as_str()).unwrap_or(what) } else { what };
            let k = t.replace(['_', '-'], " ");
            k.split(' ').filter(|w| !w.is_empty()).map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
        });
        let mut group = base.clone();
        let mut k = 2;
        while !self.group_parts(&group).is_empty() || self.scene.find(&group).is_some() {
            group = format!("{base} {k}");
            k += 1;
        }
        self.edit = None;
        self.rig = None;
        self.sculpt_obj = None;
        self.paint_obj = None;
        if undo {
            self.push_undo();
        }
        let n = parts.len();
        let mut rooms: Vec<String> = Vec::new();
        for pt in parts {
            let name = self.scene.unique_name(&format!("{group}/{}", pt.name));
            if let Some((r, rest)) = pt.name.split_once('/') {
                if rest.contains('/') && !rooms.iter().any(|x| x == r) {
                    rooms.push(r.to_string());
                }
            }
            let o = pt.into_object(name);
            self.scene.objects.push(o);
        }
        self.scene.deselect_all();
        let idx = self.group_parts(&group);
        let (lo, hi) = self.bounds_of(&idx).unwrap_or((org, org));
        Ok(json!({
            "built": what,
            "group": group,
            "parts": n,
            "location": r3(org),
            "yaw": yaw,
            "size": r3(hi - lo),
            "bounds": [r3(lo), r3(hi)],
            "contains": rooms,
            "next": format!("Move/turn/copy/delete it all with group name:'{group}'. Edit single parts by their names (scene_inspect group:'{group}' lists them). Hide '{group}/Roof' parts (group op hide part:'Roof') to see inside."),
        }))
    }

    pub fn mcp_group(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let g = c.get("name").or_else(|| c.get("group")).and_then(|v| v.as_str()).ok_or("group needs name (a build's group name)")?.trim_end_matches('/').to_string();
        let mut idx = self.group_parts(&g);
        if idx.is_empty() {
            let have: Vec<String> = self.groups_json().iter().filter_map(|v| v["name"].as_str().map(String::from)).collect();
            return Err(format!("no group \"{g}\". Groups: {}", if have.is_empty() { "none yet (make one with build)".into() } else { have.join(", ") }));
        }
        if let Some(f) = c.get("part").and_then(|v| v.as_str()) {
            let f = f.to_ascii_lowercase();
            idx.retain(|&i| self.scene.objects[i].name.to_ascii_lowercase().contains(&f));
            if idx.is_empty() {
                return Err(format!("no part of \"{g}\" has \"{f}\" in its name"));
            }
        }
        let op = c.get("op").and_then(|v| v.as_str()).unwrap_or("list").to_ascii_lowercase();
        let (lo, hi) = self.bounds_of(&idx).unwrap_or_default();
        let bottom = vec3((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
        if op != "list" {
            self.edit = None;
            if undo {
                self.push_undo();
            }
        }
        match op.as_str() {
            "list" | "parts" => {
                let names: Vec<&str> = idx.iter().map(|&i| self.scene.objects[i].name.as_str()).collect();
                Ok(json!({"group": g, "parts": names, "location": r3(bottom), "size": r3(hi - lo)}))
            }
            "move" | "translate" | "transform" | "set" => {
                let d = match (v3(c, "offset")?, v3(c, "location")?.or(v3(c, "position")?)) {
                    (Some(o), _) => o,
                    (None, Some(l)) if c.get("delta").and_then(|v| v.as_bool()) == Some(true) => l,
                    (None, Some(l)) => l - bottom,
                    _ => Vec3::ZERO,
                };
                for &i in &idx {
                    self.scene.objects[i].pos += d;
                }
                if let Some(y) = num(c, "yaw").or_else(|| c.get("rotation").and_then(|r| r.as_array()).and_then(|a| a.get(2)).and_then(|v| v.as_f64()).map(|v| v as f32)) {
                    self.rotate_parts(&idx, bottom + d, y);
                }
                Ok(json!({"group": g, "moved": idx.len(), "location": r3(bottom + d)}))
            }
            "rotate" | "turn" => {
                let y = num(c, "yaw").or_else(|| num(c, "angle")).or_else(|| num(c, "degrees")).ok_or("rotate needs yaw (degrees)")?;
                self.rotate_parts(&idx, bottom, y);
                Ok(json!({"group": g, "turned": idx.len(), "yaw": y}))
            }
            "delete" | "remove" => {
                let mut keep = vec![true; self.scene.objects.len()];
                for &i in &idx {
                    keep[i] = false;
                }
                let mut it = keep.iter();
                self.scene.objects.retain(|_| *it.next().unwrap());
                self.scene.active = None;
                Ok(json!({"group": g, "deleted": idx.len()}))
            }
            "duplicate" | "copy" => {
                let off = v3(c, "offset")?.unwrap_or(vec3(hi.x - lo.x + 2.0, 0.0, 0.0));
                let base = c.get("new_name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| g.clone());
                let mut ng = base.clone();
                let mut k = 2;
                while !self.group_parts(&ng).is_empty() {
                    ng = format!("{base} {k}");
                    k += 1;
                }
                for &i in &idx {
                    let mut o = self.scene.objects[i].clone();
                    o.name = self.scene.unique_name(&format!("{ng}{}", &o.name[g.len()..]));
                    o.uid = next_id();
                    o.pos += off;
                    o.selected = false;
                    self.scene.objects.push(o);
                }
                Ok(json!({"group": ng, "copied_from": g, "parts": idx.len(), "offset": r3(off)}))
            }
            "hide" | "show" => {
                let v = op == "show";
                for &i in &idx {
                    self.scene.objects[i].visible = v;
                    self.scene.objects[i].selected = false;
                }
                Ok(json!({"group": g, "visible": v, "parts": idx.len()}))
            }
            "color" | "colour" | "material" | "recolor" => {
                for &i in &idx {
                    let mut one = json!({});
                    for k in ["color", "metallic", "roughness", "emission"] {
                        if let Some(v) = c.get(k) {
                            one[k] = v.clone();
                        }
                    }
                    self.apply_props(i, &one)?;
                }
                Ok(json!({"group": g, "changed": idx.len()}))
            }
            o => Err(format!("unknown group op \"{o}\" (list, move, rotate, delete, duplicate, hide, show, color)")),
        }
    }

    fn rotate_parts(&mut self, idx: &[usize], pivot: Vec3, yaw: f32) {
        let (s, co) = yaw.to_radians().sin_cos();
        for &i in idx {
            let o = &mut self.scene.objects[i];
            let d = o.pos - pivot;
            o.pos = pivot + vec3(d.x * co - d.y * s, d.x * s + d.y * co, d.z);
            o.rot.z += yaw;
        }
    }
}
