//! Saving and opening `.nexus` files, OBJ export, and the file screens
//! (name prompt, file browser, preferences).

use crate::app::*;
use crate::gfx::*;
use crate::scene::*;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const EXT: &str = "nexus";

/// Everything a `.nexus` file stores (JSON).
#[derive(Serialize, Deserialize)]
pub struct SaveFile {
    pub app: String,
    pub version: u32,
    pub scene: Scene,
    pub frame: i32,
    pub frame_start: i32,
    pub frame_end: i32,
    pub fps: f32,
    pub res: [f32; 2],
    pub world_color: [f32; 3],
    pub world_strength: f32,
    #[serde(default)]
    pub engine_pt: bool,
    #[serde(default = "d_samples")]
    pub pt_samples: u32,
    #[serde(default = "d_bounces")]
    pub pt_bounces: u32,
    #[serde(default = "d_pct")]
    pub res_pct: f32,
    #[serde(default)]
    pub physics: crate::physics::PhysWorld,
    #[serde(default)]
    pub game: crate::game::GameSettings,
}

fn d_samples() -> u32 {
    32
}
fn d_bounces() -> u32 {
    4
}
fn d_pct() -> f32 {
    50.0
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextPurpose {
    SaveAs,
    Rename,
    RenameBone,
    ExportObj,
    ExportRoblox,
    PlayerName,
    JoinCode,
    Relay,
    Webhook,
    Chat,
    GameTitle,
    BehaviorText,
    LoginServer,
    /// Import Image: a picture's web address.
    ImageLink,
    /// Animator: a reference video's web address.
    VideoLink,
    /// Connect AI: the AI server (relay) address.
    AiServer,
    /// UI Creator: 0 text, 1 name, 2 image id, 3 export name.
    Ui(u8),
}

fn writable(d: &Path) -> bool {
    if std::fs::create_dir_all(d).is_err() {
        return false;
    }
    let probe = d.join(".probe");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Where files are saved: the Documents folder on desktop/iOS (visible in the
/// Files app on iPhone), the app's own storage on Android.
pub fn docs_dir() -> PathBuf {
    if let Ok(d) = std::env::var("NEXUS_DOCS") {
        return PathBuf::from(d);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "android") {
        candidates.push("/storage/emulated/0/Android/data/com.nexusworks.nexusworks/files".into());
        candidates.push("/data/data/com.nexusworks.nexusworks/files".into());
    } else if cfg!(target_os = "ios") {
        if let Ok(h) = std::env::var("HOME") {
            candidates.push(PathBuf::from(h).join("Documents"));
        }
    } else {
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
        if let Ok(h) = home {
            // Saves from before the rename stay where they are.
            let old = PathBuf::from(&h).join("Documents").join("NexusWorks");
            if old.is_dir() {
                candidates.push(old);
            }
            candidates.push(PathBuf::from(h).join("Documents").join("Zalinius"));
        }
    }
    candidates.push(std::env::temp_dir().join("Zalinius"));
    for c in &candidates {
        if writable(c) {
            return c.clone();
        }
    }
    candidates.pop().unwrap()
}

/// Where exports (.rbxm, .obj, .glb, meshes, renders) are written first: the app
/// folder, which always works. `publish_export` then copies them somewhere people
/// can find them (Android Downloads, iPhone Save to Files).
pub fn export_dir() -> PathBuf {
    docs_dir()
}

fn public_names() -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<PathBuf, String>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// Copies exported files to the device's shared place; remembers it for `nice_path`.
pub fn publish_export(paths: &[PathBuf]) {
    use crate::share::Published;
    let label = match crate::share::publish(paths) {
        Published::Downloads(_) => Some(("Downloads/Zalinius/".to_string(), true)),
        Published::SaveSheet => Some(("Files > On My iPhone > Zalinius/".to_string(), true)),
        Published::Failed(e) => Some((format!("the app folder (couldn't copy to Downloads: {e}) "), false)),
        Published::None => None,
    };
    if let Some((l, ok)) = label {
        let mut m = public_names().lock().unwrap_or_else(|e| e.into_inner());
        for p in paths {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            m.insert(p.clone(), if ok { format!("{l}{name}") } else { format!("{l}{}", p.display()) });
        }
    }
}

/// Writes an exported file to the app folder, then publishes it.
pub fn write_export(file: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let d = export_dir();
    let _ = std::fs::create_dir_all(&d);
    let p = d.join(file);
    std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    publish_export(std::slice::from_ref(&p));
    Ok(p)
}

/// A short, readable place for a toast: "Downloads/Zalinius/house.rbxm".
pub fn nice_path(p: &Path) -> String {
    if let Some(n) = public_names().lock().ok().and_then(|m| m.get(p).cloned()) {
        return n;
    }
    let s = p.display().to_string();
    for pre in ["/storage/emulated/0/", "/sdcard/"] {
        if let Some(r) = s.strip_prefix(pre) {
            return r.to_string();
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        if let Some(r) = s.strip_prefix(&h) {
            return format!("~{r}");
        }
    }
    s
}

/// Keeps a user-typed file name safe: no folders, no odd characters.
pub fn clean_name(name: &str) -> String {
    let base = name.trim().trim_end_matches(&format!(".{EXT}")).trim_end_matches(".obj").trim_end_matches(".png");
    let s: String = base.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "untitled".into()
    } else {
        s.chars().take(64).collect()
    }
}

#[derive(Clone)]
pub struct FileEntry {
    pub name: String,
    pub modified: u64,
    pub size: u64,
}

pub fn list_files() -> Vec<FileEntry> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(docs_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some(EXT) {
                continue;
            }
            let md = e.metadata().ok();
            let modified = md.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            v.push(FileEntry {
                name: p.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string(),
                modified,
                size: md.map_or(0, |m| m.len()),
            });
        }
    }
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

pub fn ago(secs: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let d = now.saturating_sub(secs);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86399 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86400),
    }
}

/// Wavefront OBJ of all visible mesh objects (modifiers applied, world space, Z-up → Y-up).
pub fn obj_text(app: &App) -> String {
    let mut out = String::from("# Zalinius OBJ export\n");
    let mut base = 1usize;
    for o in &app.scene.objects {
        if !o.visible || o.mesh.is_none() {
            continue;
        }
        let m = crate::mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &o.modifiers);
        let mat = o.matrix();
        out.push_str(&format!("o {}\n", o.name.replace(' ', "_")));
        for v in &m.verts {
            let w = mat.transform_point3(*v);
            out.push_str(&format!("v {:.6} {:.6} {:.6}\n", w.x, w.z, -w.y));
        }
        out.push_str(if o.smooth { "s 1\n" } else { "s off\n" });
        for f in &m.faces {
            out.push('f');
            for &i in f {
                out.push_str(&format!(" {}", base + i as usize));
            }
            out.push('\n');
        }
        for e in &m.edges {
            out.push_str(&format!("l {} {}\n", base + e[0] as usize, base + e[1] as usize));
        }
        base += m.verts.len();
    }
    out
}

#[derive(Serialize, Deserialize, Default)]
struct Prefs {
    #[serde(default)]
    theme: usize,
    #[serde(default)]
    ui_zoom: Option<f32>,
    #[serde(default)]
    player_name: String,
    #[serde(default)]
    relay: String,
    #[serde(default)]
    discord_webhook: String,
    #[serde(default)]
    discord_announce: bool,
    #[serde(default)]
    last_join: String,
    #[serde(default)]
    login_server: String,
    #[serde(default)]
    discord_token: String,
    #[serde(default)]
    discord_user: Option<crate::account::DiscordUser>,
    #[serde(default)]
    login_key: String,
    #[serde(default)]
    login_iss: String,
    #[serde(default)]
    require_login: bool,
    #[serde(default)]
    hosted_on: bool,
    #[serde(default)]
    hosted_relay: String,
    #[serde(default)]
    hosted_token: String,
    #[serde(default)]
    hosted_owner: String,
    #[serde(default)]
    hosted_link: String,
    /// Bumped when the default look changes, so older saved themes move to it once.
    #[serde(default)]
    style_v: u32,
}

impl App {
    pub fn load_prefs(&mut self) {
        let Ok(t) = std::fs::read_to_string(docs_dir().join(".prefs.json")) else { return };
        let Ok(p) = serde_json::from_str::<Prefs>(&t) else { return };
        crate::gfx::set_theme(if p.style_v < 2 { crate::gfx::STUDIO } else { p.theme });
        if let Some(z) = p.ui_zoom {
            self.ui_zoom = z.clamp(0.6, 2.0);
        }
        self.player_name = p.player_name;
        self.relay_addr = p.relay;
        self.discord_webhook = p.discord_webhook;
        self.discord_announce = p.discord_announce;
        self.join_code = p.last_join;
        self.account.server = p.login_server;
        self.account.key = p.login_key;
        self.account.key_iss = p.login_iss;
        self.account.require_login = p.require_login;
        self.hosted.on = p.hosted_on;
        // The old AI server address moved to the new Worker.
        self.hosted.relay = if p.hosted_relay.contains("roblenderstudio.workers.dev") { String::new() } else { p.hosted_relay };
        self.hosted.session = crate::hosted::Session { token: p.hosted_token, owner: p.hosted_owner, link: p.hosted_link };
        // A link made on the old AI server is useless now: make a new one.
        if self.hosted.session.link.contains("roblenderstudio.workers.dev") {
            self.hosted.session = Default::default();
        }
        if !p.discord_token.is_empty() {
            self.account.token = p.discord_token;
            self.account.user = p.discord_user;
        }
    }

    pub fn save_prefs(&self) {
        let p = Prefs {
            theme: crate::gfx::theme_index(),
            ui_zoom: Some(self.ui_zoom),
            player_name: self.player_name.clone(),
            relay: self.relay_addr.clone(),
            discord_webhook: self.discord_webhook.clone(),
            discord_announce: self.discord_announce,
            last_join: self.join_code.clone(),
            login_server: self.account.server.clone(),
            discord_token: self.account.token.clone(),
            discord_user: self.account.user.clone(),
            login_key: self.account.key.clone(),
            login_iss: self.account.key_iss.clone(),
            require_login: self.account.require_login,
            hosted_on: self.hosted.on,
            hosted_relay: self.hosted.relay.clone(),
            hosted_token: self.hosted.session.token.clone(),
            hosted_owner: self.hosted.session.owner.clone(),
            hosted_link: self.hosted.session.link.clone(),
            style_v: 2,
        };
        if let Ok(t) = serde_json::to_string(&p) {
            let _ = std::fs::write(docs_dir().join(".prefs.json"), t);
        }
    }

    pub fn to_save_file(&self) -> SaveFile {
        SaveFile {
            app: "Zalinius".into(),
            version: 1,
            scene: self.scene_at_rest(),
            frame: self.frame,
            frame_start: self.frame_start,
            frame_end: self.frame_end,
            fps: self.fps,
            res: [self.res.0, self.res.1],
            world_color: [self.world_color.r, self.world_color.g, self.world_color.b],
            world_strength: self.world_strength,
            engine_pt: self.engine_pt,
            pt_samples: self.pt_samples,
            pt_bounces: self.pt_bounces,
            res_pct: self.res_pct,
            physics: self.phys_world,
            game: self.game_settings.clone(),
        }
    }

    pub fn save_named(&mut self, name: &str) -> Result<PathBuf, String> {
        let name = clean_name(name);
        let path = docs_dir().join(format!("{name}.{EXT}"));
        let json = serde_json::to_string(&self.to_save_file()).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))?;
        self.current_file = Some(name);
        Ok(path)
    }

    pub fn open_named(&mut self, name: &str) -> Result<PathBuf, String> {
        let name = clean_name(name);
        let path = docs_dir().join(format!("{name}.{EXT}"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let f: SaveFile = serde_json::from_str(&text).map_err(|e| format!("Not a Zalinius file: {e}"))?;
        if self.game.is_some() {
            self.game_stop(true);
        }
        self.phys_stop();
        self.push_undo();
        self.exit_modes();
        self.scene = f.scene;
        self.phys_world = f.physics;
        self.game_settings = f.game;
        for o in &mut self.scene.objects {
            o.uid = next_id();
            o.tex_rev = next_id();
            o.touch();
            o.selected = false;
        }
        if self.scene.active.map_or(false, |a| a >= self.scene.objects.len()) {
            self.scene.active = None;
        }
        if let Some(a) = self.scene.active {
            self.scene.objects[a].selected = true;
        }
        self.frame_start = f.frame_start;
        self.frame_end = f.frame_end.max(f.frame_start + 1);
        self.fps = f.fps.max(1.0);
        self.res = (f.res[0].max(16.0), f.res[1].max(16.0));
        self.world_color = Color::new(f.world_color[0], f.world_color[1], f.world_color[2], 1.0);
        self.world_strength = f.world_strength;
        self.engine_pt = f.engine_pt;
        self.pt_samples = f.pt_samples.max(1);
        self.pt_bounces = f.pt_bounces.max(1);
        self.res_pct = f.res_pct.clamp(5.0, 100.0);
        self.set_frame(f.frame);
        self.current_file = Some(name);
        Ok(path)
    }

    /// Writes a Roblox file (see `rbx_export`) into the documents folder.
    pub fn export_roblox_named(&mut self, name: &str, what: crate::rbx_export::What, rig: Option<&str>, format: &str) -> Result<(PathBuf, crate::rbx_export::Export), String> {
        let mut e = self.roblox_export(what, rig, format, name)?;
        let path = write_export(&format!("{}.{}", clean_name(name), e.ext), &std::mem::take(&mut e.bytes))?;
        Ok((path, e))
    }

    pub fn export_obj_named(&mut self, name: &str) -> Result<PathBuf, String> {
        write_export(&format!("{}.obj", clean_name(name)), obj_text(self).as_bytes())
    }

    pub fn save_current(&mut self) {
        match self.current_file.clone() {
            Some(n) => match self.save_named(&n) {
                Ok(_) => self.toast(format!("Saved \"{n}\"")),
                Err(e) => self.toast(format!("Save failed: {e}")),
            },
            None => self.begin_save_as(),
        }
    }

    pub fn begin_text(&mut self, purpose: TextPurpose, initial: String) {
        self.text_purpose = purpose;
        self.text_input = initial;
        self.modal = Modal::TextInput;
        while get_char_pressed().is_some() {}
        if self.mobile {
            macroquad::miniquad::window::show_keyboard(true);
        }
    }

    pub fn begin_save_as(&mut self) {
        let n = self.current_file.clone().unwrap_or_else(|| "untitled".into());
        self.begin_text(TextPurpose::SaveAs, n);
    }

    pub fn begin_rename(&mut self) {
        let Some(o) = self.scene.active_obj() else {
            return self.toast("No active object");
        };
        let n = o.name.clone();
        self.begin_text(TextPurpose::Rename, n);
    }

    pub fn export_obj_ui(&mut self) {
        let n = self.current_file.clone().unwrap_or_else(|| "export".into());
        self.begin_text(TextPurpose::ExportObj, n);
    }

    pub fn open_browser(&mut self) {
        self.open_confirm = None;
        self.modal = Modal::Open;
    }

    pub fn rename_active(&mut self, new_name: &str) -> Result<String, String> {
        let a = self.scene.active.ok_or("No active object")?;
        let n = new_name.trim();
        if n.is_empty() {
            return Err("Empty name".into());
        }
        if self.scene.objects[a].name == n {
            return Ok(n.into());
        }
        let n = self.scene.unique_name(n);
        self.push_undo();
        let old = std::mem::replace(&mut self.scene.objects[a].name, n.clone());
        self.fix_skin_names(&old, &n);
        self.scene.renamed(&old, &n);
        Ok(n)
    }

    fn finish_text(&mut self) {
        let t = self.text_input.clone();
        self.modal = Modal::None;
        if self.mobile {
            macroquad::miniquad::window::show_keyboard(false);
        }
        match self.text_purpose {
            TextPurpose::SaveAs => match self.save_named(&t) {
                Ok(p) => self.toast(format!("Saved {}", p.file_name().and_then(|s| s.to_str()).unwrap_or(""))),
                Err(e) => self.toast(format!("Save failed: {e}")),
            },
            TextPurpose::Rename => match self.rename_active(&t) {
                Ok(n) => self.toast(format!("Renamed to \"{n}\"")),
                Err(e) => self.toast(e),
            },
            TextPurpose::RenameBone => match self.rename_bone(&t) {
                Ok(n) => self.toast(format!("Bone renamed to \"{n}\"")),
                Err(e) => self.toast(e),
            },
            TextPurpose::ExportRoblox => match self.export_roblox_named(&t, crate::rbx_export::What::Scene, None, "rbxm") {
                Ok((p, _)) => self.toast(format!("Saved to {} - in Roblox Studio: right-click Workspace > Insert from File", nice_path(&p))),
                Err(e) => self.toast(format!("Export failed: {e}")),
            },
            TextPurpose::ExportObj => match self.export_obj_named(&t) {
                Ok(p) => self.toast(format!("Saved to {}", nice_path(&p))),
                Err(e) => self.toast(format!("Export failed: {e}")),
            },
            TextPurpose::PlayerName => {
                self.player_name = t.trim().chars().take(24).collect();
                self.save_prefs();
                self.modal = Modal::Team;
            }
            TextPurpose::JoinCode => {
                self.join_code = t.trim().to_string();
                self.save_prefs();
                if !self.join_code.is_empty() {
                    let c = self.join_code.clone();
                    self.net_join(&c);
                }
                self.modal = Modal::Team;
            }
            TextPurpose::Relay => {
                self.relay_addr = t.trim().to_string();
                self.save_prefs();
                self.modal = Modal::Team;
            }
            TextPurpose::LoginServer => {
                self.account.server = t.trim().to_string();
                self.save_prefs();
                self.modal = Modal::Team;
            }
            TextPurpose::Webhook => {
                self.discord_webhook = t.trim().to_string();
                self.save_prefs();
                self.modal = Modal::Team;
            }
            TextPurpose::Chat => {
                self.net_chat(&t);
                if self.game.is_none() {
                    self.modal = Modal::Team;
                }
            }
            TextPurpose::GameTitle => {
                if !t.trim().is_empty() {
                    self.game_settings.title = t.trim().to_string();
                }
            }
            TextPurpose::BehaviorText => self.set_behavior_text(&t),
            TextPurpose::ImageLink => {
                if !t.trim().is_empty() {
                    self.start_import(t.trim());
                }
            }
            TextPurpose::VideoLink => {
                if !t.trim().is_empty() {
                    self.start_video(Some(t.trim().to_string()));
                }
            }
            TextPurpose::AiServer => {
                // Blank = the default server. A new server needs a new link.
                self.hosted.relay = t.trim().to_string();
                self.hosted.session = Default::default();
                self.hosted.on = true;
                self.hosted.start();
                self.save_prefs();
                self.toast(format!("Connecting to {} - copy the new link into your AI", self.hosted.base()));
            }
            TextPurpose::Ui(k) => self.ui_text_done(k, &t),
        }
    }

    // ------------------------------------------------------------------ screens

    fn paste_into_text(&mut self, max: usize) {
        if let Some(t) = crate::clip::paste() {
            let t: String = t.chars().filter(|c| !c.is_control()).collect();
            for c in t.chars() {
                if self.text_input.chars().count() >= max {
                    break;
                }
                self.text_input.push(c);
            }
        }
    }

    pub fn draw_text_input(&mut self) {
        let s = self.s();
        let fs = self.fs();
        // Typing
        let max = match self.text_purpose {
            TextPurpose::Webhook => 400,
            TextPurpose::LoginServer => 200,
            TextPurpose::ImageLink | TextPurpose::VideoLink => 2000,
            TextPurpose::AiServer => 300,
            TextPurpose::Chat | TextPurpose::BehaviorText => 300,
            TextPurpose::JoinCode | TextPurpose::Relay => 120,
            _ => 64,
        };
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper);
        while let Some(c) = get_char_pressed() {
            if !c.is_control() && !ctrl && self.text_input.chars().count() < max {
                self.text_input.push(c);
            }
        }
        if ctrl && is_key_pressed(KeyCode::V) {
            self.paste_into_text(max);
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.text_input.pop();
        }
        let cancel_key = is_key_pressed(KeyCode::Escape);
        let ok_key = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);

        let title = match self.text_purpose {
            TextPurpose::SaveAs => "Save As",
            TextPurpose::Rename => "Rename Object",
            TextPurpose::RenameBone => "Rename Bone",
            TextPurpose::ExportObj => "Export OBJ",
            TextPurpose::ExportRoblox => "Export to Roblox (.rbxm)",
            TextPurpose::PlayerName => "Your Name",
            TextPurpose::JoinCode => "Join a Session - invite code",
            TextPurpose::Relay => "Relay Server (for internet play)",
            TextPurpose::Webhook => "Discord Webhook URL",
            TextPurpose::LoginServer => "Login Server",
            TextPurpose::ImageLink => "Image link (https://...)",
            TextPurpose::VideoLink => "Video link (.mp4 / .mov / .gif)",
            TextPurpose::AiServer => "AI server address",
            TextPurpose::Chat => "Chat",
            TextPurpose::GameTitle => "Game Title",
            TextPurpose::BehaviorText => "Text",
            TextPurpose::Ui(0) => "Text",
            TextPurpose::Ui(1) => "Element name",
            TextPurpose::Ui(2) => "Roblox image ID (numbers)",
            TextPurpose::Ui(_) => "Export UI to Roblox (.rbxmx)",
        };
        let w = (360.0 * s).min(screen_width() - 20.0 * s);
        // On phones the keyboard covers the bottom half: keep the box high.
        let r = self.modal_box(w, 150.0 * s);
        let r = if self.mobile { Rect::new(r.x, (screen_height() * 0.12).min(r.y), r.w, r.h) } else { r };
        round_rect(r, 8.0 * s, Theme::menu());
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        self.fonts.draw(title, r.x + 14.0 * s, r.y + 20.0 * s, fs * 1.1, Theme::text());
        let fr = Rect::new(r.x + 14.0 * s, r.y + 40.0 * s, r.w - 28.0 * s, 34.0 * s);
        round_rect(fr, 4.0 * s, Theme::field());
        round_rect_outline(fr, 4.0 * s, 1.0, Theme::accent());
        let shown = format!("{}{}", self.text_input, if (get_time() * 2.0) as i64 % 2 == 0 { "|" } else { " " });
        self.fonts.draw_fit(&shown, fr.x + 8.0 * s, fr.center().y, fs, fr.w - 16.0 * s, Theme::text());
        if self.click(fr) && self.mobile {
            macroquad::miniquad::window::show_keyboard(true);
        }
        let hint = match self.text_purpose {
            TextPurpose::SaveAs | TextPurpose::ExportObj | TextPurpose::ExportRoblox => format!("in {}", docs_dir().display()),
            TextPurpose::JoinCode => "e.g. 192.168.1.20 (same Wi-Fi) or ROOM@relay.example.com".into(),
            TextPurpose::Relay => "host[:port] of a nexus-relay server; empty = same Wi-Fi only".into(),
            TextPurpose::Webhook => "Discord: Server Settings > Integrations > Webhooks > Copy URL".into(),
            TextPurpose::LoginServer => "Blank = your relay on port 9882, e.g. https://relay.example.com".into(),
            TextPurpose::ImageLink => "Long-press a picture on Google > Copy image address".into(),
            TextPurpose::VideoLink => "A direct link to a video file (not a YouTube page)".into(),
            TextPurpose::AiServer => format!("Your Cloudflare Worker, e.g. https://name.you.workers.dev. Blank = {}", crate::hosted::DEFAULT_RELAY),
            _ => String::new(),
        };
        if !hint.is_empty() {
            self.fonts.draw_fit(&hint, r.x + 14.0 * s, r.y + 88.0 * s, fs * 0.85, r.w - 28.0 * s, Theme::text_dim());
        }
        if matches!(self.text_purpose, TextPurpose::JoinCode | TextPurpose::Relay | TextPurpose::Webhook | TextPurpose::LoginServer | TextPurpose::Chat | TextPurpose::BehaviorText | TextPurpose::ImageLink | TextPurpose::VideoLink | TextPurpose::AiServer) {
            let pr = Rect::new(r.x + r.w - 84.0 * s, r.y + 8.0 * s, 70.0 * s, 24.0 * s);
            if self.button(pr, "Paste", false) {
                self.paste_into_text(max);
            }
        }
        let bw = (r.w - 28.0 * s - 8.0 * s) / 2.0;
        let by = r.y + r.h - 44.0 * s;
        let cancel = self.button(Rect::new(r.x + 14.0 * s, by, bw, 32.0 * s), "Cancel", false);
        let ok_label = match self.text_purpose {
            TextPurpose::SaveAs => "Save",
            TextPurpose::Rename | TextPurpose::RenameBone => "Rename",
            TextPurpose::ExportObj | TextPurpose::ExportRoblox => "Export",
            TextPurpose::JoinCode => "Join",
            TextPurpose::Chat => "Send",
            _ => "OK",
        };
        let ok = self.button(Rect::new(r.x + 22.0 * s + bw, by, bw, 32.0 * s), ok_label, true);
        if ok || ok_key {
            self.finish_text();
        } else if cancel || cancel_key {
            self.modal = Modal::None;
            if self.mobile {
                macroquad::miniquad::window::show_keyboard(false);
            }
        }
    }

    pub fn draw_open(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let files = list_files();
        let w = (440.0 * s).min(screen_width() - 16.0 * s);
        let row = if self.mobile || self.ptr.touch { 44.0 } else { 34.0 } * s;
        let h = (110.0 * s + row * files.len().max(1) as f32).min(screen_height() - 40.0 * s);
        let r = self.modal_box(w, h);
        round_rect(r, 8.0 * s, Theme::menu());
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        icon(Icon::Folder, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 16.0 * s, Theme::text());
        self.fonts.draw("Open", r.x + 38.0 * s, r.y + 22.0 * s, fs * 1.1, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let dir = docs_dir().display().to_string();
        self.fonts.draw_fit(&dir, r.x + 14.0 * s, r.y + 50.0 * s, fs * 0.85, r.w - 28.0 * s, Theme::text_dim());
        let list = Rect::new(r.x + 8.0 * s, r.y + 66.0 * s, r.w - 16.0 * s, r.h - 76.0 * s);
        if files.is_empty() {
            self.fonts.draw_centered("No saved files yet - use File > Save", list.center().x, list.y + row / 2.0, fs, Theme::text_dim());
            return;
        }
        clip(Some(list));
        let mut y = list.y;
        let mut open = None;
        let mut delete = None;
        for f in &files {
            let rr = Rect::new(list.x, y, list.w, row - 2.0 * s);
            let cur = self.current_file.as_deref() == Some(f.name.as_str());
            if self.hover(rr) || cur {
                round_rect(rr, 4.0 * s, if cur { with_alpha(Theme::accent(), 0.45) } else { Theme::row_hover() });
            }
            icon(Icon::Save, vec2(rr.x + 16.0 * s, rr.center().y), 14.0 * s, Theme::text_dim());
            let del = Rect::new(rr.x + rr.w - row, rr.y, row, rr.h);
            let confirm = self.open_confirm.as_deref() == Some(f.name.as_str());
            self.fonts.draw_fit(&f.name, rr.x + 32.0 * s, rr.center().y - 7.0 * s, fs, del.x - rr.x - 40.0 * s, Theme::text());
            let meta = format!("{}  ·  {:.0} KB", ago(f.modified), f.size as f32 / 1024.0);
            self.fonts.draw_fit(&meta, rr.x + 32.0 * s, rr.center().y + 8.0 * s, fs * 0.8, del.x - rr.x - 40.0 * s, Theme::text_dim());
            if confirm {
                round_rect(del, 4.0 * s, hex(0xb23b3b));
            }
            icon(Icon::Trash, del.center(), 14.0 * s, if confirm { WHITE } else { Theme::text_dim() });
            if self.click(del) {
                delete = Some((f.name.clone(), confirm));
            } else if self.click(rr) {
                open = Some(f.name.clone());
            }
            y += row;
        }
        clip(None);
        if let Some((n, confirmed)) = delete {
            if confirmed {
                let _ = std::fs::remove_file(docs_dir().join(format!("{n}.{EXT}")));
                if self.current_file.as_deref() == Some(n.as_str()) {
                    self.current_file = None;
                }
                self.open_confirm = None;
                self.toast(format!("Deleted \"{n}\""));
            } else {
                self.open_confirm = Some(n);
                self.toast("Tap the bin again to delete");
            }
        }
        if let Some(n) = open {
            self.modal = Modal::None;
            match self.open_named(&n) {
                Ok(_) => self.toast(format!("Opened \"{n}\"")),
                Err(e) => self.toast(e),
            }
        }
    }

    pub fn draw_prefs(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (460.0 * s).min(screen_width() - 16.0 * s);
        let r = self.modal_box(w, (344.0 * s).min(screen_height() - 16.0 * s));
        round_rect(r, 8.0 * s, Theme::menu());
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        icon(Icon::Ai, vec2(r.x + 22.0 * s, r.y + 22.0 * s), 18.0 * s, Theme::active());
        self.fonts.draw("Preferences", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.05, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 16.0 * s;
        let tw = r.w - 32.0 * s;
        let tab_w = (tw - 8.0 * s) / 3.0;
        let rh = 30.0 * s;
        let bw = (tw - 8.0 * s) / 2.0;
        // Tabs stay put; the page under them scrolls when the screen is short.
        let tabs_y = r.y + 44.0 * s;
        for (i, (tab, label)) in [(PrefTab::Display, "Display"), (PrefTab::Hosted, "Connect AI"), (PrefTab::Local, "Local server")].into_iter().enumerate() {
            let rect = Rect::new(x + i as f32 * (tab_w + 4.0 * s), tabs_y, tab_w, rh);
            if self.button(rect, label, self.pref_tab == tab) {
                self.pref_tab = tab;
                self.modal_scroll = 0.0;
            }
        }
        let top = tabs_y - r.y + rh + 6.0 * s;
        let sc = self.modal_scroll_begin(r, top);
        let y_top = r.y + top + 16.0 * s;
        let mut y = y_top - sc;
        match self.pref_tab {
            PrefTab::Hosted => {
                let (status, online) = self.hosted.status();
                let col = if online { hex(0x6cc070) } else if self.hosted.running() { hex(0xe0b050) } else { Theme::text_dim() };
                let status = if self.hosted.running() { status } else { "Off".to_string() };
                draw_circle(x + 5.0 * s, y, 4.0 * s, col);
                self.fonts.draw_fit(&status, x + 16.0 * s, y, fs, tw - 16.0 * s, Theme::text());
                y += 24.0 * s;
                let on = self.hosted.on;
                if self.checkbox(Rect::new(x, y, tw, rh), "Let AI apps control Zalinius", on) {
                    self.hosted.on = !on;
                    if self.hosted.on {
                        self.hosted.start();
                    } else {
                        self.hosted.stop_worker();
                    }
                    self.save_prefs();
                }
                y += rh + 6.0 * s;
                // The server, with a way out when it can't be reached.
                let base = self.hosted.base();
                self.fonts.draw_fit(&format!("Server: {}", base.trim_start_matches("https://")), x, y + 10.0 * s, fs * 0.82, tw, Theme::text_dim());
                y += 22.0 * s;
                let bw3 = (tw - 16.0 * s) / 3.0;
                if self.button(Rect::new(x, y, bw3, 32.0 * s), "Retry", false) {
                    self.hosted.on = true;
                    self.hosted.start();
                    self.save_prefs();
                }
                if self.button(Rect::new(x + bw3 + 8.0 * s, y, bw3, 32.0 * s), "Change server", false) {
                    let cur = self.hosted.relay.clone();
                    self.begin_text(TextPurpose::AiServer, cur);
                }
                if self.button(Rect::new(x + 2.0 * (bw3 + 8.0 * s), y, bw3, 32.0 * s), "Use Wi-Fi instead", false) {
                    self.pref_tab = PrefTab::Local;
                }
                y += 40.0 * s;
                let offline = self.hosted.running() && !online && status.to_ascii_lowercase().contains("reach");
                if offline {
                    for (i, line) in [
                        "The AI server isn't answering. If it's your Worker, open",
                        "Cloudflare > Workers & Pages > your worker and check it's",
                        "deployed and its workers.dev address is on. Zalinius keeps",
                        "retrying. Same Wi-Fi? Use the Local server tab meanwhile.",
                    ]
                    .iter()
                    .enumerate()
                    {
                        self.fonts.draw_fit(line, x, y + 20.0 * i as f32 * s, fs * 0.85, tw, hex(0xe0b050));
                    }
                    y += 86.0 * s;
                }
                self.fonts.draw("Your private AI link", x, y, fs * 0.85, Theme::text_dim());
                y += 18.0 * s;
                let link = self.hosted.session.link.clone();
                let shown = if link.is_empty() { "Turn it on to get a link".to_string() } else { link.clone() };
                self.fonts.draw_fit(&shown, x, y, fs * 0.82, tw, Theme::active());
                y += 12.0 * s;
                if self.button(Rect::new(x, y, bw, 38.0 * s), "Copy link", false) && !link.is_empty() {
                    crate::clip::copy(&link);
                    self.toast("AI link copied - keep it private");
                }
                if self.button(Rect::new(x + bw + 8.0 * s, y, bw, 38.0 * s), "New link", false) {
                    // Forget the old link so anyone holding it loses access.
                    self.hosted.session = Default::default();
                    self.hosted.on = true;
                    self.hosted.start();
                    self.save_prefs();
                    self.toast("Making a new link - the old one stops working");
                }
                y += 50.0 * s;
                for (i, line) in [
                    "Paste the link into ChatGPT, Claude, Gemini, Grok",
                    "or Claude Code as a custom MCP connector.",
                    "Works from anywhere, even with Zalinius in the background.",
                    "Anyone with the link can edit your scene.",
                ]
                .iter()
                .enumerate()
                {
                    self.fonts.draw_fit(line, x, y + 22.0 * i as f32 * s, fs * 0.9, tw, Theme::text_dim());
                }
                y += 100.0 * s;
                y = self.draw_ai_activity(x, y, tw);
            }
            PrefTab::Local => {
                let (status, col) = match &self.mcp {
                    Some(m) if m.error.is_none() => (format!("Running on port {}", m.port), hex(0x6cc070)),
                    Some(m) => (format!("Not running: {}", m.error.clone().unwrap_or_default()), hex(0xe06060)),
                    None => ("Off".to_string(), Theme::text_dim()),
                };
                draw_circle(x + 5.0 * s, y, 4.0 * s, col);
                self.fonts.draw_fit(&status, x + 16.0 * s, y, fs, tw - 16.0 * s, Theme::text());
                y += 24.0 * s;
                let on = self.mcp.as_ref().map_or(false, |m| m.error.is_none());
                if self.checkbox(Rect::new(x, y, tw, rh), "Enable MCP server", on) {
                    if on {
                        self.stop_mcp();
                    } else {
                        self.start_mcp(self.mcp_lan);
                    }
                }
                y += rh + 2.0 * s;
                let lan = self.mcp_lan;
                if self.checkbox(Rect::new(x, y, tw, rh), "Wi-Fi access (requires token)", lan) {
                    self.mcp_lan = !lan;
                    self.start_mcp(self.mcp_lan);
                }
                y += rh + 14.0 * s;
                let url = self.mcp_url();
                let running = on;
                self.fonts.draw("Endpoint", x, y, fs * 0.85, Theme::text_dim());
                y += 18.0 * s;
                let cbw = 70.0 * s;
                let ur = Rect::new(x, y, tw - cbw - 6.0 * s, rh);
                round_rect(ur, 4.0 * s, Theme::field());
                self.fonts.draw_fit(&url, ur.x + 8.0 * s, ur.center().y, fs * 0.9, ur.w - 16.0 * s, Theme::text());
                if self.button(Rect::new(x + tw - cbw, y, cbw, rh), "Copy", false) {
                    self.copy_to_clipboard(&url, "Endpoint copied", running);
                }
                y += rh + 8.0 * s;
                if self.mcp_lan {
                    let tok = self.mcp.as_ref().map(|m| m.token.clone()).unwrap_or_default();
                    let tr = Rect::new(x, y, tw - cbw - 6.0 * s, rh);
                    round_rect(tr, 4.0 * s, Theme::field());
                    self.fonts.draw_fit(&format!("Token: {tok}"), tr.x + 8.0 * s, tr.center().y, fs * 0.9, tr.w - 16.0 * s, Theme::active());
                    if self.button(Rect::new(x + tw - cbw, y, cbw, rh), "Copy", false) {
                        self.copy_to_clipboard(&tok, "Token copied", running);
                    }
                    y += rh + 12.0 * s;
                }
                self.fonts.draw("Connect an AI agent:", x, y, fs * 0.85, Theme::text_dim());
                y += 16.0 * s;
                if self.button(Rect::new(x, y, bw, rh), "Copy Claude command", false) {
                    let cmd = format!("claude mcp add --transport http zalinius \"{url}\"");
                    self.copy_to_clipboard(&cmd, "Command copied - paste it in a terminal", running);
                }
                if self.button(Rect::new(x + bw + 8.0 * s, y, bw, rh), "Copy JSON config", false) {
                    let json = format!("{{\n  \"mcpServers\": {{\n    \"zalinius\": {{ \"type\": \"http\", \"url\": \"{url}\" }}\n  }}\n}}");
                    self.copy_to_clipboard(&json, "JSON config copied (Cursor, Claude Desktop, ...)", running);
                }
                y += rh + 10.0 * s;
            }
            PrefTab::Display => {
                self.fonts.draw("Interface size", x, y, fs, Theme::text_dim());
                y += 18.0 * s;
                if self.button(Rect::new(x, y, bw, rh), "Smaller UI", false) {
                    self.act(Action::UiSmaller);
                    self.modal = Modal::Prefs;
                }
                if self.button(Rect::new(x + bw + 8.0 * s, y, bw, rh), "Larger UI", false) {
                    self.act(Action::UiBigger);
                    self.modal = Modal::Prefs;
                }
                y += rh + 12.0 * s;
                self.fonts.draw("Theme", x, y, fs * 0.85, Theme::text_dim());
                y += 14.0 * s;
                let cols = 3;
                let cw = (tw - 8.0 * s * (cols - 1) as f32) / cols as f32;
                let cur = crate::gfx::theme_index();
                for (i, t) in crate::gfx::THEMES.iter().enumerate() {
                    let br = Rect::new(x + (i % cols) as f32 * (cw + 8.0 * s), y + (i / cols) as f32 * (rh + 6.0 * s), cw, rh);
                    // A swatch of the theme's own colours.
                    round_rect(br, 4.0 * s, hex(t.header));
                    round_rect(Rect::new(br.x + 3.0 * s, br.y + br.h - 6.0 * s, br.w - 6.0 * s, 3.0 * s), 1.5 * s, hex(t.accent));
                    if i == cur {
                        round_rect_outline(br, 4.0 * s, 2.0 * s, hex(t.accent));
                    } else if self.hover(br) {
                        round_rect_outline(br, 4.0 * s, 1.0, Theme::outline());
                    }
                    self.fonts.draw_centered(t.name, br.center().x, br.center().y - 1.5 * s, fs * 0.82, hex(t.text));
                    if self.click(br) {
                        self.act(Action::Theme(i as u8));
                        self.modal = Modal::Prefs;
                    }
                }
                let rows = crate::gfx::THEMES.len().div_ceil(cols);
                y += rows as f32 * (rh + 6.0 * s) + 8.0 * s;
            }
        }
        self.modal_scroll_end(y - (y_top - sc) + 16.0 * s);
    }

    /// Copies text to the system clipboard and says so.
    pub fn copy_to_clipboard(&mut self, text: &str, msg: &str, running: bool) {
        crate::clip::copy(text);
        if running {
            self.toast(msg);
        } else {
            self.toast(format!("{msg} (the MCP server is off - turn it on above)"));
        }
    }
}
