//! Properties → Game tab (behaviours and game settings), the script editor, and the
//! starter "obby" game template.

use crate::app::{Action, App, Modal, PropTab};
use crate::fx::Emit;
use crate::game::{Behavior, CamMode, GamePart};
use crate::gfx::*;
use crate::physics::Sound;
use crate::scene::{Kind, Object, Scene};
use macroquad::prelude::*;

/// The open script editor.
pub struct ScriptEditor {
    pub uid: u64,
    pub idx: usize,
    pub text: Vec<char>,
    pub cursor: usize,
    pub scroll: f32,
    pub original: String,
    pub error: Option<String>,
    pub templates: bool,
    pub help: bool,
    repeat: Option<(KeyCode, f64)>,
}

const API_HELP: &[&str] = &[
    "fn start()          when Play starts",
    "fn update(dt)       every frame (dt = seconds)",
    "fn touched(player)  a player touched this object",
    "fn collected(player)  a player collected this coin",
    "this.pos / rot / scale / color   (vec3)",
    "this.visible  this.velocity  this.name",
    "this.move(x,y,z)  this.rotate(x,y,z)  this.push(x,y,z)",
    "this.destroy()   this.set_color(\"#ff8800\")",
    "this.anything = value   (your own variables)",
    "player.name  player.pos  player.score  player.velocity",
    "player.kill()  player.win()",
    "find(\"Name\")  find_all(\"Coin\")  players()",
    "spawn(\"coin\", pos)   spawn(\"ball\", pos)",
    "message(text)  message(text, secs)  chat(text)",
    "sound(\"boing\")  vfx(\"sparks\", pos)  explode(pos)",
    "time()  random()  random(a, b)  vec3(x, y, z)",
    "store(key, value)  load(key)  end_game(text)  print(x)",
];

impl ScriptEditor {
    fn line_starts(&self) -> Vec<usize> {
        let mut v = vec![0];
        for (i, c) in self.text.iter().enumerate() {
            if *c == '\n' {
                v.push(i + 1);
            }
        }
        v
    }

    fn line_col(&self) -> (usize, usize) {
        let ls = self.line_starts();
        let line = ls.iter().rposition(|&s| s <= self.cursor).unwrap_or(0);
        (line, self.cursor - ls[line])
    }

    fn line_len(&self, ls: &[usize], line: usize) -> usize {
        let end = ls.get(line + 1).map_or(self.text.len(), |&e| e - 1);
        end - ls[line]
    }

    fn insert(&mut self, s: &str) {
        for c in s.chars() {
            if c == '\r' {
                continue;
            }
            self.text.insert(self.cursor, if c == '\t' { ' ' } else { c });
            self.cursor += 1;
        }
    }

    fn newline(&mut self) {
        let (line, _) = self.line_col();
        let ls = self.line_starts();
        let start = ls[line];
        let indent: String = self.text[start..].iter().take_while(|c| **c == ' ').collect();
        let before: String = self.text[start..self.cursor].iter().collect();
        let extra = if before.trim_end().ends_with('{') { "    " } else { "" };
        self.insert(&format!("\n{indent}{extra}"));
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.text.remove(self.cursor);
        }
    }

    fn key(&mut self, k: KeyCode) {
        let ls = self.line_starts();
        let (line, col) = self.line_col();
        match k {
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => {
                if self.cursor < self.text.len() {
                    self.text.remove(self.cursor);
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.text.len()),
            KeyCode::Up if line > 0 => self.cursor = ls[line - 1] + col.min(self.line_len(&ls, line - 1)),
            KeyCode::Down if line + 1 < ls.len() => self.cursor = ls[line + 1] + col.min(self.line_len(&ls, line + 1)),
            KeyCode::Home => self.cursor = ls[line],
            KeyCode::End => self.cursor = ls[line] + self.line_len(&ls, line),
            _ => {}
        }
    }
}

impl App {
    // ------------------------------------------------------------------ Properties → Game

    pub fn props_game(&mut self, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        // Play.
        let playing = self.game.is_some();
        let pr = Rect::new(x, *y, w, rh + 8.0 * s);
        round_rect(pr, 6.0 * s, if playing { hex(0xb03a3a) } else { hex(0x2f8f4e) });
        if self.hover(pr) {
            round_rect_outline(pr, 6.0 * s, 1.5, Theme::text());
        }
        icon(if playing { Icon::Stop } else { Icon::Play }, vec2(pr.x + 18.0 * s, pr.center().y), 14.0 * s, WHITE);
        self.fonts.draw(if self.mobile { "Play Game" } else { "Play Game  (F5)" }, pr.x + 34.0 * s, pr.center().y, self.fs(), WHITE);
        if self.click(pr) {
            self.act(Action::GamePlay);
        }
        *y += pr.h + 6.0 * s;
        let tr = Rect::new(x, *y, w, rh);
        let label = match &self.net {
            Some(n) => format!("Team Create: {} here - open", n.peers.len() + 1),
            None => "Team Create & Multiplayer...".to_string(),
        };
        if self.button(tr, &label, self.net.is_some()) {
            self.modal = Modal::Team;
        }
        *y += rh + 10.0 * s;

        // Behaviours of the active object.
        let ai = self.scene.active.filter(|&i| i < self.scene.objects.len());
        let hh = rh;
        if self.panel_header(Rect::new(x, *y, w, hh), "Behaviours") {
            *y += hh + 6.0 * s;
            match ai {
                None => {
                    self.fonts.draw_fit("Select an object to give it behaviours", x + 4.0 * s, *y + rh / 2.0, self.fs(), w, Theme::text_dim());
                    *y += rh + 6.0 * s;
                }
                Some(ai) => self.props_behaviors(ai, x, y, w),
            }
        } else {
            *y += hh + 6.0 * s;
        }

        if self.panel_header(Rect::new(x, *y, w, hh), "Game Settings") {
            *y += hh + 6.0 * s;
            let lw = self.label_w(w);
            self.fonts.draw_right("Title", x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
            let title = self.game_settings.title.clone();
            if self.button(Rect::new(x + lw, *y, w - lw, rh), &title, false) {
                self.begin_text(crate::files::TextPurpose::GameTitle, title);
            }
            *y += rh + 4.0 * s;
            self.caption(x, y, "Camera");
            let labels: Vec<&str> = CamMode::ALL.iter().map(|c| c.label()).collect();
            let cur = CamMode::ALL.iter().position(|c| *c == self.game_settings.camera).unwrap_or(0);
            if let Some(i) = self.chips(x, y, w, &labels, cur) {
                self.game_settings.camera = CamMode::ALL[i];
            }
            let mut st = self.game_settings.clone();
            if let Some(v) = self.num_row(x, y, w, "g.walk", "Walk Speed", st.walk_speed, 0.5, 0.5, 50.0, "m/s") {
                st.walk_speed = v;
            }
            if let Some(v) = self.num_row(x, y, w, "g.jump", "Jump Height", st.jump_height, 0.2, 0.0, 30.0, "m") {
                st.jump_height = v;
            }
            if let Some(v) = self.num_row(x, y, w, "g.grav", "Gravity", st.player_gravity, 0.1, 0.1, 10.0, "×") {
                st.player_gravity = v;
            }
            if let Some(v) = self.num_row(x, y, w, "g.respawn", "Respawn Below", st.respawn_height, 1.0, -1000.0, 100.0, "m") {
                st.respawn_height = v;
            }
            if let Some(v) = self.num_row(x, y, w, "g.time", "Time Limit", st.time_limit, 10.0, 0.0, 3600.0, "s") {
                st.time_limit = v.round();
            }
            if let Some(v) = self.num_row(x, y, w, "g.score", "Score to Win", st.score_to_win as f32, 1.0, 0.0, 9999.0, "") {
                st.score_to_win = v.round() as i32;
            }
            if let Some(v) = self.num_row(x, y, w, "g.maxp", "Max Players", st.max_players as f32, 1.0, 1.0, 32.0, "") {
                st.max_players = v.round() as u32;
            }
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Name tags", st.show_names) {
                st.show_names = !st.show_names;
            }
            *y += rh + 2.0 * s;
            if self.checkbox(Rect::new(x + lw, *y, w - lw, rh), "Floor at Z = 0", self.phys_world.floor) {
                self.phys_world.floor = !self.phys_world.floor;
            }
            *y += rh + 6.0 * s;
            self.game_settings = st;
            if self.button(Rect::new(x, *y, w, rh), "New Game from Template (Obby)", false) {
                self.act(Action::NewGame);
            }
            *y += rh + 10.0 * s;
        } else {
            *y += hh + 6.0 * s;
        }
    }

    fn props_behaviors(&mut self, ai: usize, x: f32, y: &mut f32, w: f32) {
        let s = self.s();
        let rh = self.row_h();
        let lw = self.label_w(w);
        let uid = self.scene.objects[ai].uid;
        let bs = self.scene.objects[ai].behaviors.clone();
        let mut remove = None;
        let mut changed: Option<(usize, Behavior)> = None;
        for (bi, b) in bs.iter().enumerate() {
            // Title row with a remove button.
            let head = Rect::new(x, *y, w, rh);
            round_rect(head, 4.0 * s, Theme::widget());
            icon(Icon::Sparkle, vec2(head.x + 12.0 * s, head.center().y), 11.0 * s, hex(0x4fc3a1));
            self.fonts.draw(b.label(), head.x + 24.0 * s, head.center().y, self.fs(), Theme::text());
            if self.icon_button(Rect::new(head.x + head.w - rh, head.y, rh, rh), Icon::Trash, false, true) {
                remove = Some(bi);
            }
            *y += rh + 4.0 * s;
            let id = format!("b{uid}.{bi}");
            let mut nb = b.clone();
            match &mut nb {
                Behavior::Coin { points } => {
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.p"), "Points", *points as f32, 1.0, -999.0, 999.0, "") {
                        *points = v.round() as i32;
                    }
                }
                Behavior::JumpPad { power } => {
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.p"), "Power", *power, 1.0, 0.0, 200.0, "m/s") {
                        *power = v;
                    }
                }
                Behavior::SpeedPad { boost, seconds } => {
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.b"), "Boost", *boost, 0.1, 0.1, 10.0, "×") {
                        *boost = v;
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.s"), "Seconds", *seconds, 0.5, 0.1, 60.0, "s") {
                        *seconds = v;
                    }
                }
                Behavior::Teleport { target } => {
                    self.fonts.draw_right("Target", x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    let shown = if target.is_empty() { "(tap to choose)".to_string() } else { target.clone() };
                    if self.button(Rect::new(x + lw, *y, w - lw, rh), &shown, false) {
                        self.beh_edit = Some((uid, bi));
                        self.begin_text(crate::files::TextPurpose::BehaviorText, target.clone());
                    }
                    *y += rh + 2.0 * s;
                    self.fonts.draw_fit("Type the name of the object to arrive at", x + 4.0 * s, *y + 8.0 * s, self.fs() * 0.85, w, Theme::text_dim());
                    *y += 18.0 * s;
                }
                Behavior::Spin { speed } => {
                    if let Some(v) = self.vec_rows(x, y, w, &format!("{id}.v"), "Speed", *speed, 10.0, "°/s") {
                        *speed = v;
                    }
                }
                Behavior::Bob { height, period } => {
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.h"), "Height", *height, 0.1, 0.0, 50.0, "m") {
                        *height = v;
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.p"), "Period", *period, 0.2, 0.1, 60.0, "s") {
                        *period = v;
                    }
                }
                Behavior::Mover { offset, period } => {
                    if let Some(v) = self.vec_rows(x, y, w, &format!("{id}.o"), "Move By", *offset, 0.5, "m") {
                        *offset = v;
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.p"), "Period", *period, 0.2, 0.1, 60.0, "s") {
                        *period = v;
                    }
                }
                Behavior::Enemy { speed, range } => {
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.s"), "Speed", *speed, 0.2, 0.0, 50.0, "m/s") {
                        *speed = v;
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.r"), "Range", *range, 1.0, 0.0, 500.0, "m") {
                        *range = v;
                    }
                }
                Behavior::Emitter { effect, size, rate } => {
                    let labels: Vec<&str> = Emit::ALL.iter().map(|e| e.label()).collect();
                    let cur = Emit::ALL.iter().position(|e| e == effect).unwrap_or(0);
                    if let Some(i) = self.chips(x, y, w, &labels, cur) {
                        *effect = Emit::ALL[i];
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.s"), "Size", *size, 0.05, 0.05, 10.0, "m") {
                        *size = v;
                    }
                    if let Some(v) = self.num_row(x, y, w, &format!("{id}.r"), "Rate", *rate, 0.1, 0.0, 5.0, "×") {
                        *rate = v;
                    }
                }
                Behavior::TouchSound { sound } => {
                    let labels: Vec<&str> = Sound::ALL.iter().map(|e| e.label()).collect();
                    let cur = Sound::ALL.iter().position(|e| e == sound).unwrap_or(0);
                    if let Some(i) = self.chips(x, y, w, &labels, cur) {
                        *sound = Sound::ALL[i];
                        self.play_sound(*sound, 0.8);
                    }
                }
                Behavior::Label { text } => {
                    self.fonts.draw_right("Text", x + lw - 8.0 * s, *y + rh / 2.0, self.fs(), Theme::text_dim());
                    if self.button(Rect::new(x + lw, *y, w - lw, rh), text, false) {
                        self.beh_edit = Some((uid, bi));
                        self.begin_text(crate::files::TextPurpose::BehaviorText, text.clone());
                    }
                    *y += rh + 4.0 * s;
                }
                Behavior::Script { code } => {
                    let first = code.lines().find(|l| !l.trim().is_empty()).unwrap_or("(empty)").to_string();
                    self.fonts.draw_fit(&first, x + 6.0 * s, *y + rh / 2.0, self.fs() * 0.9, w - 12.0 * s, Theme::text_dim());
                    *y += rh;
                    match crate::script::check(code) {
                        Ok(_) => self.fonts.draw(&format!("{} lines - OK", code.lines().count()), x + 6.0 * s, *y + 8.0 * s, self.fs() * 0.85, hex(0x6bcf63)),
                        Err(e) => self.fonts.draw_fit(&e, x + 6.0 * s, *y + 8.0 * s, self.fs() * 0.85, w - 12.0 * s, hex(0xff7070)),
                    }
                    *y += 20.0 * s;
                    if self.button(Rect::new(x, *y, w, rh), "Edit Script...", true) {
                        self.open_script_editor(uid, bi);
                    }
                    *y += rh + 4.0 * s;
                }
                Behavior::Spawn => self.hint_row(x, y, w, "Players start on top of this"),
                Behavior::Checkpoint => self.hint_row(x, y, w, "Touch to respawn here later"),
                Behavior::Kill => self.hint_row(x, y, w, "Touching it sends players back"),
                Behavior::Goal => self.hint_row(x, y, w, "Touch to win the game"),
                Behavior::Ghost => self.hint_row(x, y, w, "Players and parts pass through"),
            }
            if nb != *b {
                changed = Some((bi, nb));
            }
            *y += 6.0 * s;
        }
        if let Some((bi, nb)) = changed {
            self.scene.objects[ai].behaviors[bi] = nb;
        }
        if let Some(bi) = remove {
            self.push_undo();
            self.scene.objects[ai].behaviors.remove(bi);
        }
        self.caption(x, y, "Add Behaviour");
        let defs = Behavior::defaults();
        let labels: Vec<&str> = defs.iter().map(|b| b.label()).collect();
        if let Some(i) = self.chips(x, y, w, &labels, usize::MAX) {
            self.push_undo();
            let b = defs[i].clone();
            let is_script = matches!(b, Behavior::Script { .. });
            self.scene.objects[ai].behaviors.push(b);
            if is_script {
                let bi = self.scene.objects[ai].behaviors.len() - 1;
                self.open_script_editor(uid, bi);
            }
        }
        *y += 4.0 * s;
    }

    fn hint_row(&mut self, x: f32, y: &mut f32, w: f32, text: &str) {
        let s = self.s();
        self.fonts.draw_fit(text, x + 6.0 * s, *y + 9.0 * s, self.fs() * 0.9, w - 12.0 * s, Theme::text_dim());
        *y += 20.0 * s;
    }

    /// Text typed for a Label / Teleport behaviour.
    pub fn set_behavior_text(&mut self, t: &str) {
        let Some((uid, bi)) = self.beh_edit.take() else { return };
        let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == uid) else { return };
        match o.behaviors.get_mut(bi) {
            Some(Behavior::Label { text }) => *text = t.to_string(),
            Some(Behavior::Teleport { target }) => *target = t.trim().to_string(),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ script editor

    pub fn open_script_editor(&mut self, uid: u64, idx: usize) {
        let Some(o) = self.scene.objects.iter().find(|o| o.uid == uid) else { return };
        let Some(Behavior::Script { code }) = o.behaviors.get(idx) else { return };
        let text: Vec<char> = code.chars().collect();
        self.script_edit = Some(ScriptEditor { uid, idx, cursor: text.len(), text, scroll: 0.0, original: code.clone(), error: None, templates: false, help: false, repeat: None });
        self.modal = Modal::Script;
        while get_char_pressed().is_some() {}
        if self.mobile {
            macroquad::miniquad::window::show_keyboard(true);
        }
    }

    fn close_script_editor(&mut self, keep: bool) {
        if let Some(ed) = self.script_edit.take() {
            let code: String = ed.text.iter().collect();
            if keep && code != ed.original {
                self.push_undo();
            }
            if let Some(o) = self.scene.objects.iter_mut().find(|o| o.uid == ed.uid) {
                if let Some(Behavior::Script { code: c }) = o.behaviors.get_mut(ed.idx) {
                    *c = if keep { code } else { ed.original };
                }
            }
        }
        self.modal = Modal::None;
        if self.mobile {
            macroquad::miniquad::window::show_keyboard(false);
        }
    }

    pub fn draw_script_editor(&mut self) {
        let Some(mut ed) = self.script_edit.take() else {
            self.modal = Modal::None;
            return;
        };
        let s = self.s();
        let fs = self.fs();
        let (sw, sh) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
        let m = if self.mobile { 4.0 * s } else { 30.0 * s };
        // Phones: keep clear of the on-screen keyboard (lower half).
        let h = if self.mobile { sh * 0.52 } else { sh - 2.0 * m };
        let r = Rect::new(m, m, sw - 2.0 * m, h);
        round_rect(r, 8.0 * s, hex(0x1e1f24));
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        let name = self.scene.objects.iter().find(|o| o.uid == ed.uid).map(|o| o.name.clone()).unwrap_or_default();
        self.fonts.draw(&format!("Script - {name}"), r.x + 12.0 * s, r.y + 18.0 * s, fs * 1.1, WHITE);
        // Toolbar.
        let bh = 26.0 * s;
        let labels = ["Done", "Cancel", "Templates", "API", "Paste", "Copy"];
        let mut bx = r.x + r.w - 8.0 * s;
        let mut clicked = None;
        for (i, l) in labels.iter().enumerate().rev() {
            let bw = self.fonts.width(l, fs) + 18.0 * s;
            bx -= bw;
            if self.button(Rect::new(bx, r.y + 6.0 * s, bw, bh), l, i == 0) {
                clicked = Some(i);
            }
            bx -= 4.0 * s;
        }
        let top = r.y + 38.0 * s;
        let area = Rect::new(r.x + 8.0 * s, top, r.w - 16.0 * s, r.y + r.h - top - 30.0 * s);
        round_rect(area, 4.0 * s, hex(0x15161a));
        // Keys (with repeat for held keys).
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
        while let Some(c) = get_char_pressed() {
            if !c.is_control() && !ctrl && !ed.templates {
                ed.insert(&c.to_string());
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            ed.newline();
        }
        if is_key_pressed(KeyCode::Tab) {
            ed.insert("    ");
        }
        if ctrl && is_key_pressed(KeyCode::V) {
            clicked = Some(4);
        }
        let now = get_time();
        for k in [KeyCode::Backspace, KeyCode::Delete, KeyCode::Left, KeyCode::Right, KeyCode::Up, KeyCode::Down, KeyCode::Home, KeyCode::End] {
            if is_key_pressed(k) {
                ed.key(k);
                ed.repeat = Some((k, now + 0.4));
            } else if let Some((rk, t)) = ed.repeat {
                if rk == k && is_key_down(k) && now >= t {
                    ed.key(k);
                    ed.repeat = Some((k, now + 0.035));
                }
            }
        }
        if let Some((rk, _)) = ed.repeat {
            if !is_key_down(rk) {
                ed.repeat = None;
            }
        }
        // Text.
        let lh = 18.0 * s;
        let cfs = fs * 0.98;
        let gutter = 34.0 * s;
        let ls = ed.line_starts();
        let (cl, cc) = ed.line_col();
        // Keep the cursor visible.
        let cy = cl as f32 * lh;
        if cy - ed.scroll > area.h - lh * 1.5 {
            ed.scroll = cy - area.h + lh * 1.5;
        }
        if cy < ed.scroll {
            ed.scroll = cy;
        }
        if self.hover(area) && self.ptr.wheel != 0.0 {
            ed.scroll = (ed.scroll - self.ptr.wheel * lh * 3.0).max(0.0);
        }
        if self.ptr.down && self.ptr.moved && hit_r(area, self.ptr.press_pos) {
            ed.scroll = (ed.scroll - self.ptr.delta.y).clamp(0.0, (ls.len() as f32 * lh - area.h * 0.5).max(0.0));
        }
        clip(Some(area));
        let first = (ed.scroll / lh) as usize;
        for li in first..ls.len() {
            let ly = area.y + 6.0 * s + li as f32 * lh - ed.scroll + lh / 2.0;
            if ly > area.y + area.h + lh {
                break;
            }
            let start = ls[li];
            let line: String = ed.text[start..start + ed.line_len(&ls, li)].iter().collect();
            self.fonts.draw_right(&(li + 1).to_string(), area.x + gutter - 8.0 * s, ly, cfs * 0.85, hex(0x5c6070));
            let col = if line.trim_start().starts_with("//") { hex(0x6a9955) } else { hex(0xd4d4d4) };
            // Keywords in a different colour (simple highlighting).
            if col == hex(0x6a9955) {
                self.fonts.draw(&line, area.x + gutter, ly, cfs, col);
            } else {
                let mut tx = area.x + gutter;
                for word in split_keep(&line) {
                    let c = match word.as_str() {
                        "fn" | "let" | "if" | "else" | "return" | "while" | "for" | "in" | "loop" | "break" | "continue" | "true" | "false" | "const" => hex(0xc586c0),
                        "this" => hex(0x569cd6),
                        w if w.starts_with('"') => hex(0xce9178),
                        w if w.chars().next().map_or(false, |c| c.is_ascii_digit()) => hex(0xb5cea8),
                        _ => hex(0xd4d4d4),
                    };
                    self.fonts.draw(&word, tx, ly, cfs, c);
                    tx += self.fonts.width(&word, cfs);
                }
            }
            if li == cl && (get_time() * 2.0) as i64 % 2 == 0 {
                let pre: String = ed.text[start..start + cc].iter().collect();
                let x = area.x + gutter + self.fonts.width(&pre, cfs);
                draw_line(x, ly - lh * 0.45, x, ly + lh * 0.45, 1.5 * s, hex(0xffffff));
            }
        }
        clip(None);
        // Tap to place the cursor.
        if self.ptr.released && !self.ptr.moved && hit_r(area, self.ptr.pos) && !ed.templates && !ed.help {
            let li = (((self.ptr.pos.y - area.y - 6.0 * s + ed.scroll) / lh) as usize).min(ls.len() - 1);
            let start = ls[li];
            let len = ed.line_len(&ls, li);
            let mut best = (f32::MAX, 0);
            for k in 0..=len {
                let pre: String = ed.text[start..start + k].iter().collect();
                let d = (area.x + gutter + self.fonts.width(&pre, cfs) - self.ptr.pos.x).abs();
                if d < best.0 {
                    best = (d, k);
                }
            }
            ed.cursor = start + best.1;
            if self.mobile {
                macroquad::miniquad::window::show_keyboard(true);
            }
        }
        // Status line.
        let code: String = ed.text.iter().collect();
        let status = match crate::script::check(&code) {
            Ok(_) => ("No errors".to_string(), hex(0x6bcf63)),
            Err(e) => (e, hex(0xff7070)),
        };
        self.fonts.draw_fit(&status.0, r.x + 12.0 * s, r.y + r.h - 15.0 * s, fs * 0.9, r.w - 24.0 * s, status.1);
        // Overlays: templates / API help.
        if ed.templates {
            let tw = 280.0 * s;
            let tr = Rect::new(r.x + r.w - tw - 10.0 * s, r.y + 36.0 * s, tw, (crate::script::TEMPLATES.len() as f32 * 30.0 + 10.0) * s);
            round_rect(tr, 6.0 * s, Theme::menu());
            round_rect_outline(tr, 6.0 * s, 1.0, Theme::outline());
            for (i, (name, src)) in crate::script::TEMPLATES.iter().enumerate() {
                let ir = Rect::new(tr.x + 5.0 * s, tr.y + 5.0 * s + i as f32 * 30.0 * s, tw - 10.0 * s, 28.0 * s);
                if self.button(ir, name, false) {
                    ed.text = src.chars().collect();
                    ed.cursor = ed.text.len();
                    ed.templates = false;
                    ed.scroll = 0.0;
                }
            }
        }
        if ed.help {
            let hw = (430.0 * s).min(r.w - 20.0 * s);
            let hr = Rect::new(r.x + r.w - hw - 10.0 * s, r.y + 36.0 * s, hw, (API_HELP.len() as f32 * 19.0 + 14.0) * s);
            round_rect(hr, 6.0 * s, Theme::menu());
            round_rect_outline(hr, 6.0 * s, 1.0, Theme::outline());
            for (i, l) in API_HELP.iter().enumerate() {
                self.fonts.draw_fit(l, hr.x + 10.0 * s, hr.y + 16.0 * s + i as f32 * 19.0 * s, fs * 0.9, hw - 20.0 * s, Theme::text());
            }
        }
        let mut close = None;
        match clicked {
            Some(0) => close = Some(true),
            Some(1) => close = Some(false),
            Some(2) => {
                ed.templates = !ed.templates;
                ed.help = false;
            }
            Some(3) => {
                ed.help = !ed.help;
                ed.templates = false;
            }
            Some(4) => {
                if let Some(t) = crate::clip::paste() {
                    ed.insert(&t);
                }
            }
            Some(5) => {
                crate::clip::copy(&code);
                self.toast("Script copied");
            }
            _ => {}
        }
        if is_key_pressed(KeyCode::Escape) {
            if ed.templates || ed.help {
                ed.templates = false;
                ed.help = false;
            } else {
                close = Some(true);
            }
        }
        self.script_edit = Some(ed);
        if let Some(keep) = close {
            self.close_script_editor(keep);
        }
    }

    // ------------------------------------------------------------------ template

    /// A small obstacle course ("obby"): platforms over lava, coins, a moving
    /// platform, a spinning bar, a jump pad, a checkpoint and a goal.
    pub fn load_game_template(&mut self) {
        if self.game.is_some() {
            self.game_stop(false);
        }
        self.phys_stop_quiet();
        let mut sc = Scene::default_scene();
        sc.objects.retain(|o| o.kind != Kind::Cube);
        if let Some(l) = sc.objects.iter_mut().find(|o| o.kind == Kind::Light) {
            l.pos = vec3(10.0, -6.0, 14.0);
        }
        let cube = |sc: &Scene, name: &str, pos: Vec3, half: Vec3, col: u32| -> Object {
            let mut o = Object::new(sc.unique_name(name), Kind::Cube);
            o.pos = pos;
            o.scale = half;
            o.color = hex(col);
            o.roughness = 0.7;
            o
        };
        let push = |sc: &mut Scene, o: Object| {
            sc.objects.push(o);
        };
        // Lava.
        let mut lava = cube(&sc, "Lava", vec3(16.0, 0.0, -0.3), vec3(30.0, 18.0, 0.3), 0xff4a1c);
        lava.emission = 1.2;
        lava.behaviors = vec![Behavior::Kill, Behavior::Emitter { effect: Emit::Smoke, size: 2.0, rate: 0.4 }];
        push(&mut sc, lava);
        // Spawn island.
        let island = cube(&sc, "Start Island", vec3(0.0, 0.0, 0.5), vec3(2.5, 2.5, 0.5), 0x5fa85a);
        push(&mut sc, island);
        let mut sp = GamePart::SpawnPoint.make(sc.unique_name("Spawn Point"), vec3(0.0, 0.0, 1.0));
        sp.pos = vec3(-0.8, 0.0, 1.04);
        push(&mut sc, sp);
        let mut fire = GamePart::Campfire.make(sc.unique_name("Campfire"), vec3(1.2, 1.3, 1.0));
        fire.pos.z = 1.08;
        push(&mut sc, fire);
        let mut sign = GamePart::Sign.make(sc.unique_name("Sign"), vec3(1.6, -1.6, 1.6));
        sign.behaviors = vec![Behavior::Label { text: "Reach the golden platform!".into() }];
        sign.pos.z = 1.5;
        push(&mut sc, sign);
        // Stepping stones with coins.
        let steps = [(4.6, 0.0, 1.2), (7.6, 1.0, 1.7), (10.6, -0.4, 2.2)];
        for (i, (x, y, z)) in steps.iter().enumerate() {
            let p = cube(&sc, "Step", vec3(*x, *y, z - 0.25), vec3(1.0, 1.0, 0.25), [0x4d96ff, 0xb983ff, 0xffc93c][i]);
            push(&mut sc, p);
            let c = GamePart::Coin.make(sc.unique_name("Coin"), vec3(*x, *y, z + 0.8));
            push(&mut sc, c);
        }
        // A platform that vanishes after you touch it (script).
        let mut fall = cube(&sc, "Crumbly Step", vec3(13.4, 0.0, 2.4), vec3(1.0, 1.0, 0.2), 0xc69c6d);
        fall.behaviors = vec![Behavior::Script { code: crate::script::TEMPLATES[6].1.to_string() }];
        push(&mut sc, fall);
        // Moving platform.
        let mut mover = GamePart::MovingPlatform.make(sc.unique_name("Moving Platform"), vec3(16.6, -2.0, 2.4));
        mover.pos = vec3(16.6, -2.0, 2.4);
        mover.behaviors = vec![Behavior::Mover { offset: vec3(0.0, 4.0, 0.0), period: 3.0 }];
        push(&mut sc, mover);
        // Checkpoint island with a spinning bar.
        let ck_island = cube(&sc, "Checkpoint Island", vec3(21.5, 0.0, 2.25), vec3(2.6, 2.6, 0.25), 0x5fa85a);
        push(&mut sc, ck_island);
        let mut ck = GamePart::Checkpoint.make(sc.unique_name("Checkpoint"), vec3(20.0, 0.0, 2.5));
        ck.pos = vec3(19.8, 0.0, 2.55);
        push(&mut sc, ck);
        let mut bar = GamePart::Spinner.make(sc.unique_name("Spinner"), vec3(21.8, 0.0, 2.8));
        bar.pos = vec3(22.0, 0.0, 2.85);
        bar.behaviors = vec![Behavior::Spin { speed: vec3(0.0, 0.0, 100.0) }, Behavior::Kill];
        push(&mut sc, bar);
        let c = GamePart::Coin.make(sc.unique_name("Coin"), vec3(22.0, 1.8, 3.3));
        push(&mut sc, c);
        // Jump pad up to the goal.
        let mut pad = GamePart::JumpPad.make(sc.unique_name("Jump Pad"), vec3(23.6, 1.4, 2.5));
        pad.pos = vec3(23.4, 1.6, 2.55);
        pad.behaviors = vec![Behavior::JumpPad { power: 15.0 }];
        push(&mut sc, pad);
        let goal_island = cube(&sc, "Goal Island", vec3(28.0, 1.6, 4.75), vec3(2.0, 2.0, 0.25), 0xd4b03a);
        push(&mut sc, goal_island);
        let mut goal = GamePart::Goal.make(sc.unique_name("Goal"), vec3(28.4, 1.6, 5.0));
        goal.pos = vec3(28.4, 1.6, 5.05);
        push(&mut sc, goal);
        let c = GamePart::Coin.make(sc.unique_name("Coin"), vec3(26.8, 1.0, 5.8));
        push(&mut sc, c);
        let mut fountain = GamePart::Fountain.make(sc.unique_name("Fountain"), vec3(27.2, 3.0, 5.0));
        fountain.pos = vec3(26.9, 2.9, 5.2);
        fountain.scale = vec3(0.5, 0.5, 0.2);
        push(&mut sc, fountain);
        for (i, p) in [vec3(2.2, -2.2, 1.0), vec3(-2.2, 2.2, 1.0), vec3(23.8, -2.3, 2.5)].iter().enumerate() {
            let mut t = GamePart::Torch.make(sc.unique_name("Torch"), *p);
            t.pos = *p + Vec3::Z * 0.6;
            let _ = i;
            push(&mut sc, t);
        }
        if let Some(cam) = sc.objects.iter_mut().find(|o| o.kind == Kind::Camera) {
            cam.pos = vec3(-8.0, -14.0, 12.0);
            cam.rot = vec3(60.0, 0.0, -30.0);
        }
        self.scene = sc;
        self.scene.active = None;
        self.view.target = vec3(13.0, 0.0, 2.0);
        self.view.dist = 30.0;
        self.view.yaw = -60.0;
        self.view.pitch = 28.0;
        self.view.cam_view = false;
        self.world_color = Color::new(0.42, 0.62, 0.86, 1.0);
        self.world_strength = 1.0;
        self.phys_world.floor = false;
        self.game_settings = crate::game::GameSettings {
            title: "Lava Obby".into(),
            start_message: "Lava Obby\nCollect coins and reach the golden platform!".into(),
            win_message: "You win! 🏆".into(),
            respawn_height: -3.0,
            ..Default::default()
        };
        self.current_file = None;
        self.prop_tab = PropTab::Game;
        self.shading = crate::app::Shading::Material;
    }
}

fn hit_r(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

/// Splits a line into words, spaces and punctuation (keeps everything).
fn split_keep(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    for c in line.chars() {
        if in_str {
            cur.push(c);
            if c == '"' {
                out.push(std::mem::take(&mut cur));
                in_str = false;
            }
            continue;
        }
        if c == '"' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(c);
            in_str = true;
        } else if c.is_alphanumeric() || c == '_' || (c == '.' && cur.chars().next().map_or(false, |d| d.is_ascii_digit())) {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(c.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_editing() {
        let mut ed = ScriptEditor { uid: 1, idx: 0, text: "fn a() {".chars().collect(), cursor: 8, scroll: 0.0, original: String::new(), error: None, templates: false, help: false, repeat: None };
        ed.newline();
        ed.insert("x");
        assert_eq!(ed.text.iter().collect::<String>(), "fn a() {\n    x");
        ed.key(KeyCode::Up);
        assert_eq!(ed.line_col(), (0, 5));
        ed.key(KeyCode::End);
        assert_eq!(ed.cursor, 8);
        ed.key(KeyCode::Down);
        ed.backspace();
        assert_eq!(ed.text.iter().collect::<String>(), "fn a() {\n    ");
        assert_eq!(split_keep("let a = \"hi there\";").concat(), "let a = \"hi there\";");
    }
}
