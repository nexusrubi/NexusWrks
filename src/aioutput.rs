//! AI Output: what a connected AI (ChatGPT, Claude, Gemini...) is doing, shown as
//! notification cards in the 3D view and in a full log (tap a card, or View > AI Output).
//!
//! Every AI command goes through `App::mcp_tool` (Wi-Fi and the cloud link alike), which
//! calls `App::ai_note` with a short, plain description of what happened.

use crate::app::{hit, App};
use crate::gfx::*;
use macroquad::prelude::*;
use serde_json::Value;
use std::collections::VecDeque;

/// One line of AI output. Quick runs of the same kind of step merge into one line.
#[derive(Clone)]
pub struct FeedItem {
    /// When it last changed (get_time()).
    pub at: f64,
    /// Wall-clock seconds, for the log's time column.
    pub wall: u64,
    pub verb: String,
    pub names: Vec<String>,
    pub error: Option<String>,
}

impl FeedItem {
    pub fn title(&self) -> String {
        match (&self.error, self.names.len()) {
            (Some(_), _) => format!("{} failed", self.verb),
            (None, 0) => self.verb.clone(),
            (None, 1) => format!("{} {}", self.verb, self.names[0]),
            (None, n) => format!("{} {n} things", self.verb),
        }
    }

    pub fn detail(&self) -> String {
        if let Some(e) = &self.error {
            return e.clone();
        }
        if self.names.len() < 2 {
            return String::new();
        }
        let last: Vec<&str> = self.names.iter().rev().take(4).map(|s| s.as_str()).collect();
        let more = self.names.len().saturating_sub(4);
        let mut t = last.into_iter().rev().collect::<Vec<_>>().join(", ");
        if more > 0 {
            t = format!("{more} more, then {t}");
        }
        t
    }
}

pub struct AiFeed {
    pub items: VecDeque<FeedItem>,
    /// Show new lines as cards in the 3D view.
    pub show: bool,
    /// The full log panel is open.
    pub open: bool,
    pub scroll: f32,
}

impl Default for AiFeed {
    fn default() -> Self {
        AiFeed { items: VecDeque::new(), show: true, open: false, scroll: 0.0 }
    }
}

/// How long a card stays in the 3D view.
const CARD_SECS: f64 = 7.0;
const KEEP: usize = 300;

fn s_arg<'a>(c: &'a Value, k: &str) -> Option<&'a str> {
    c.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
}

/// "Added", "Moved"... for an MCP action.
pub fn verb_of(action: &str) -> String {
    let a = action.to_ascii_lowercase();
    let v = match a.as_str() {
        "create" | "add" | "add_object" | "create_object" | "duplicate" | "copy" => "Added",
        "delete" | "remove" | "delete_object" | "clear_scene" | "clear" => "Deleted",
        "set" | "transform" | "move" | "update" | "modify" | "set_transform" | "place" | "align" | "snap" => "Moved",
        "material" | "set_material" | "color" | "paint" => "Painted",
        "surface" | "texture" | "texture_preset" | "pattern" => "Textured",
        "animate" | "animation" | "anim_preset" | "keyframe" | "insert_keyframe" => "Animated",
        "custom_shape" | "sweep" | "lathe" | "extrude_shape" | "mesh_edit" | "mesh" | "boolean" | "modifier" => "Shaped",
        "prefab" | "build" | "blueprint" | "preset" => "Built",
        "rig" | "add_rig" | "r6" | "r15" | "rig_pose" | "pose" => "Rigged",
        "vfx" | "effect" | "fx" => "Effect",
        "import_image" | "image" => "Imported picture",
        "video" | "reference_video" => "Video",
        "animator" => "Animator",
        "render" => "Rendering",
        "new_scene" | "reset" => "New scene",
        "save" | "export" | "export_rbxm" => "Saved",
        "rename" => "Renamed",
        "group" | "parent" => "Grouped",
        "select" => "Selected",
        "" => "Did",
        _ => "",
    };
    if !v.is_empty() {
        return v.to_string();
    }
    let mut t = a.replace('_', " ");
    if let Some(f) = t.get(0..1) {
        t = f.to_uppercase() + &t[1..];
    }
    t
}

/// The thing a command is about: its name, else its type or preset.
pub fn subject_of(c: &Value) -> Option<String> {
    let n = s_arg(c, "name")
        .or_else(|| c.get("names").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()))
        .or_else(|| s_arg(c, "preset"))
        .or_else(|| s_arg(c, "type"))
        .or_else(|| s_arg(c, "pattern"))?;
    Some(n.chars().take(40).collect())
}

impl App {
    /// Adds a line to the AI output (merging quick runs of the same step).
    pub fn ai_note(&mut self, verb: String, names: Vec<String>, error: Option<String>) {
        let now = get_time();
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let f = &mut self.ai_feed;
        if error.is_none() {
            if let Some(last) = f.items.back_mut() {
                if last.error.is_none() && last.verb == verb && now - last.at < 2.5 && !names.is_empty() && !last.names.is_empty() {
                    last.names.extend(names);
                    last.at = now;
                    last.wall = wall;
                    return;
                }
            }
        }
        f.items.push_back(FeedItem { at: now, wall, verb, names, error });
        while f.items.len() > KEEP {
            f.items.pop_front();
        }
    }

    /// Logs one AI tool call: what was asked and how it went.
    pub fn ai_log_tool(&mut self, name: &str, args: &Value, res: &Result<Value, String>) {
        // The answer's own text (scene_command / scene_batch put their JSON there).
        let answer: Option<Value> = res
            .as_ref()
            .ok()
            .and_then(|v| v.get("content")?.as_array()?.first()?.get("text")?.as_str().map(String::from))
            .and_then(|t| serde_json::from_str(&t).ok());
        match name {
            "scene_inspect" => {
                let what = s_arg(args, "name").map(|n| vec![n.to_string()]).unwrap_or_default();
                self.ai_note("Looked at".into(), if what.is_empty() { vec!["the scene".into()] } else { what }, res.as_ref().err().cloned());
            }
            "scene_screenshot" => self.ai_note("Took a picture".into(), vec![], res.as_ref().err().cloned()),
            "scene_command" => {
                let act = s_arg(args, "action").unwrap_or("");
                let names = subject_of(args).into_iter().collect();
                self.ai_note(verb_of(act), names, res.as_ref().err().cloned());
            }
            "scene_batch" => {
                let cmds = args.get("commands").and_then(|c| c.as_array()).cloned().unwrap_or_default();
                if let Err(e) = res {
                    self.ai_note("Build".into(), vec![], Some(e.clone()));
                    return;
                }
                let failed: Vec<Value> = answer.as_ref().and_then(|a| a.get("failed")?.as_array().cloned()).unwrap_or_default();
                let bad: std::collections::HashSet<usize> = failed.iter().filter_map(|f| f.get("command")?.as_u64()).map(|i| i as usize).collect();
                let names: Vec<String> = cmds.iter().enumerate().filter(|(i, _)| !bad.contains(i)).filter_map(|(_, c)| subject_of(c)).collect();
                let done = cmds.len() - bad.len();
                if done > 0 {
                    let verb = if cmds.len() == 1 { verb_of(s_arg(&cmds[0], "action").unwrap_or("")) } else { "Built".to_string() };
                    if names.is_empty() {
                        self.ai_note(format!("{verb} {done} steps"), vec![], None);
                    } else {
                        self.ai_note(verb, names, None);
                    }
                }
                if let Some(f) = failed.first() {
                    let e = f.get("error").and_then(|e| e.as_str()).unwrap_or("error");
                    let more = if failed.len() > 1 { format!(" (+{} more)", failed.len() - 1) } else { String::new() };
                    self.ai_note(format!("{} of {} steps", failed.len(), cmds.len()), vec![], Some(format!("{e}{more}")));
                }
            }
            _ => {}
        }
    }

    /// Notification cards (top right of the 3D view) and the full log panel.
    pub fn draw_ai_feed(&mut self, vp: Rect) {
        let s = self.s();
        let fs = self.fs();
        if self.ai_feed.open {
            self.draw_ai_log(vp);
            return;
        }
        if !self.ai_feed.show {
            return;
        }
        let now = get_time();
        let live: Vec<FeedItem> = self.ai_feed.items.iter().rev().take(4).filter(|i| now - i.at < CARD_SECS).cloned().collect();
        if live.is_empty() {
            return;
        }
        let w = (300.0 * s).min(vp.w * 0.62);
        let x = vp.x + vp.w - w - if self.lay.phone { 60.0 } else { 136.0 } * s;
        let mut y = vp.y + self.vp_head() + 8.0 * s;
        let mut open = false;
        for it in live {
            let age = now - it.at;
            let a = if age > CARD_SECS - 0.6 { ((CARD_SECS - age) / 0.6) as f32 } else { 1.0 };
            let detail = it.detail();
            let h = if detail.is_empty() { 40.0 } else { 54.0 } * s;
            let r = Rect::new(x, y, w, h);
            self.overlay(r);
            round_rect(r, 9.0 * s, Color::new(0.11, 0.12, 0.15, 0.93 * a));
            let accent = if it.error.is_some() { hex(0xff5d5d) } else { hex(0x29a3ff) };
            draw_rectangle(r.x, r.y + 8.0 * s, 3.0 * s, r.h - 16.0 * s, with_alpha(accent, a));
            let ic = vec2(r.x + 22.0 * s, r.y + 20.0 * s);
            draw_circle(ic.x, ic.y, 11.0 * s, with_alpha(if it.error.is_some() { hex(0x6b2a2a) } else { hex(0x5a46c8) }, a));
            icon(Icon::Ai, ic, 12.0 * s, with_alpha(WHITE, a));
            let tx = r.x + 40.0 * s;
            let tw = r.w - 48.0 * s;
            self.fonts.draw_fit(&it.title(), tx, r.y + 20.0 * s, fs * 0.95, tw - 34.0 * s, with_alpha(WHITE, a));
            self.fonts.draw_right("AI", r.x + r.w - 10.0 * s, r.y + 20.0 * s, fs * 0.72, with_alpha(Theme::text_dim(), a));
            if !detail.is_empty() {
                let col = if it.error.is_some() { hex(0xffb0b0) } else { hex(0xb8c0cc) };
                self.fonts.draw_fit(&detail, tx, r.y + 39.0 * s, fs * 0.8, tw, with_alpha(col, a));
            }
            if self.click(r) {
                open = true;
            }
            y += h + 6.0 * s;
        }
        if open {
            self.ai_feed.open = true;
            self.ai_feed.scroll = 0.0;
        }
    }

    /// The full AI output log (like Roblox Studio's Output window).
    fn draw_ai_log(&mut self, vp: Rect) {
        let s = self.s();
        let fs = self.fs();
        let w = (440.0 * s).min(vp.w - 20.0 * s);
        let h = (320.0 * s).min(vp.h - 20.0 * s);
        let r = Rect::new(vp.x + vp.w - w - 10.0 * s, vp.y + self.vp_head() + 8.0 * s, w, h);
        self.overlay(r);
        round_rect(r, 8.0 * s, Color::new(0.12, 0.12, 0.13, 0.97));
        let head = 32.0 * s;
        round_rect(Rect::new(r.x, r.y, r.w, head), 8.0 * s, Theme::panel_head());
        draw_rectangle(r.x, r.y + head - 8.0 * s, r.w, 8.0 * s, Theme::panel_head());
        icon(Icon::Ai, vec2(r.x + 16.0 * s, r.y + head / 2.0), 13.0 * s, hex(0x9a8cff));
        self.fonts.draw("AI Output", r.x + 30.0 * s, r.y + head / 2.0, fs, Theme::text());
        let close = Rect::new(r.x + r.w - head, r.y, head, head);
        icon(Icon::Minus, close.center(), 12.0 * s, Theme::text());
        let clear = Rect::new(close.x - 58.0 * s, r.y + 5.0 * s, 54.0 * s, head - 10.0 * s);
        round_rect(clear, 5.0 * s, Theme::widget());
        self.fonts.draw_centered("Clear", clear.center().x, clear.center().y, fs * 0.82, Theme::text());
        let body = Rect::new(r.x + 8.0 * s, r.y + head + 4.0 * s, r.w - 16.0 * s, r.h - head - 8.0 * s);
        let line = 19.0 * s;
        // Lines: newest at the bottom, like an output window; drag to scroll.
        let mut lines: Vec<(String, Color)> = Vec::new();
        for it in &self.ai_feed.items {
            let t = it.wall % 86400;
            let stamp = format!("{:02}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60);
            let col = if it.error.is_some() { hex(0xff7a7a) } else { hex(0xd8dde6) };
            lines.push((format!("{stamp}  {}", it.title()), col));
            let d = it.detail();
            if !d.is_empty() {
                lines.push((format!("          {d}"), if it.error.is_some() { hex(0xffb0b0) } else { hex(0x8e96a3) }));
            }
        }
        if lines.is_empty() {
            lines.push(("Nothing yet. Connect an AI (top bar > AI) and ask it to build something:".into(), Theme::text_dim()));
            lines.push(("every step it takes shows up here.".into(), Theme::text_dim()));
        }
        let content = lines.len() as f32 * line;
        let max_scroll = (content - body.h).max(0.0);
        if self.ptr.down && hit(body, self.ptr.press_pos) && self.ptr.moved {
            self.ai_feed.scroll += self.ptr.delta.y;
        }
        let wheel = self.ptr.wheel;
        if wheel != 0.0 && hit(body, self.ptr.pos) {
            self.ai_feed.scroll += wheel.signum() * line * 3.0;
        }
        self.ai_feed.scroll = self.ai_feed.scroll.clamp(0.0, max_scroll);
        clip(Some(body));
        let mut y = body.y + body.h - content + self.ai_feed.scroll;
        if content < body.h {
            y = body.y;
        }
        for (t, c) in &lines {
            if y + line >= body.y && y <= body.y + body.h {
                self.fonts.draw_fit(t, body.x, y + line / 2.0, fs * 0.82, body.w, *c);
            }
            y += line;
        }
        clip(None);
        if self.click(close) {
            self.ai_feed.open = false;
        } else if self.click(clear) {
            self.ai_feed.items.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn describes_commands_plainly() {
        assert_eq!(verb_of("create"), "Added");
        assert_eq!(verb_of("surface"), "Textured");
        assert_eq!(verb_of("light_rig"), "Light rig");
        assert_eq!(subject_of(&json!({"action": "create", "type": "cube", "name": "Roof"})).as_deref(), Some("Roof"));
        assert_eq!(subject_of(&json!({"action": "prefab", "preset": "House"})).as_deref(), Some("House"));
        let it = FeedItem { at: 0.0, wall: 0, verb: "Added".into(), names: vec!["A".into(), "B".into(), "C".into()], error: None };
        assert_eq!(it.title(), "Added 3 things");
        assert_eq!(it.detail(), "A, B, C");
    }
}
