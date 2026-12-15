//! "Connect Roblox": link a Roblox account by putting a code in its About.
//!
//! The app looks the username up, makes a phrase of plain words (Roblox's
//! chat filter hides numbers and odd text, so words survive it), and asks the
//! player to paste it into their profile's About. Verify reads the About back
//! from Roblox's public web API; if the phrase is there, the account is theirs.
//! After that the code can be removed again. Nothing needs a password or a
//! server of our own: all of it goes straight to Roblox's public endpoints.

use crate::app::{App, Modal};
use crate::files::TextPurpose;
use crate::gfx::*;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

pub const ROBLOX_RED: u32 = 0xe2231a;

/// What a player shows of their Roblox account in multiplayer.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct RobloxBadge {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub display: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct RobloxProfile {
    pub id: u64,
    pub name: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    /// ISO date the account was made.
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub verified_badge: bool,
    #[serde(default)]
    pub friends: Option<u64>,
    #[serde(default)]
    pub followers: Option<u64>,
    #[serde(default)]
    pub following: Option<u64>,
    #[serde(default)]
    pub headshot_url: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    /// When the About code was found (unix seconds).
    #[serde(default)]
    pub verified_at: u64,
}

impl RobloxProfile {
    pub fn badge(&self) -> RobloxBadge {
        RobloxBadge { id: self.id, name: self.name.clone(), display: self.display_name.clone() }
    }
    pub fn profile_url(&self) -> String {
        profile_url(self.id)
    }
    /// "March 2014".
    pub fn joined(&self) -> String {
        let mut it = self.created.split(|c| c == '-' || c == 'T');
        let (Some(y), Some(m)) = (it.next(), it.next()) else { return String::new() };
        const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        match m.parse::<usize>() {
            Ok(i) if (1..=12).contains(&i) => format!("{} {y}", M[i - 1]),
            _ => y.to_string(),
        }
    }
}

pub fn profile_url(id: u64) -> String {
    format!("https://www.roblox.com/users/{id}/profile")
}

/// A lookup done, waiting for the code to show up in the About.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pending {
    pub id: u64,
    pub name: String,
    pub display: String,
    pub phrase: String,
    #[serde(default)]
    pub headshot_url: Option<String>,
}

enum Msg {
    Found(Pending),
    Verified(RobloxProfile),
    Refreshed(RobloxProfile),
    NotYet(String),
    Failed(String),
}

enum Img {
    Loading,
    Ready(Texture2D),
    Failed,
}

#[derive(Default)]
pub struct Roblox {
    pub profile: Option<RobloxProfile>,
    pub pending: Option<Pending>,
    /// What the background job is doing ("Looking up", "Checking", ...).
    pub busy: Option<&'static str>,
    pub status: String,
    pub status_ok: bool,
    rx: Option<Receiver<Msg>>,
    imgs: HashMap<String, Img>,
    img_tx: Option<Sender<(String, Option<Vec<u8>>)>>,
    img_rx: Option<Receiver<(String, Option<Vec<u8>>)>>,
}

// ------------------------------------------------------------------ web API

/// Roblox API host; `NEXUS_ROBLOX_API` points all of them at one test server.
fn api(service: &str) -> String {
    match std::env::var("NEXUS_ROBLOX_API") {
        Ok(base) if !base.is_empty() => format!("{}/{service}", base.trim_end_matches('/')),
        _ => format!("https://{service}.roblox.com"),
    }
}

fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(429, _) => "Roblox says too many requests - wait a minute and try again".into(),
        ureq::Error::Status(404, _) => "Roblox couldn't find that account".into(),
        ureq::Error::Status(c, _) => format!("Roblox answered HTTP {c}"),
        e => format!("can't reach Roblox ({e})"),
    }
}

fn get_json(url: &str) -> Result<Value, String> {
    let r = ureq::get(url).timeout(Duration::from_secs(12)).call().map_err(err_text)?;
    let t = r.into_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&t).map_err(|_| "Roblox sent something unexpected".to_string())
}

fn lookup(username: &str) -> Result<(u64, String, String), String> {
    let body = json!({ "usernames": [username], "excludeBannedUsers": true }).to_string();
    let r = ureq::post(&format!("{}/v1/usernames/users", api("users")))
        .timeout(Duration::from_secs(12))
        .set("Content-Type", "application/json")
        .send_string(&body)
        .map_err(err_text)?;
    let v: Value = serde_json::from_str(&r.into_string().map_err(|e| e.to_string())?).map_err(|_| "Roblox sent something unexpected")?;
    let u = v["data"].get(0).ok_or_else(|| format!("No Roblox account is called \"{username}\""))?;
    let id = u["id"].as_u64().ok_or("Roblox sent no user id")?;
    let name = u["name"].as_str().unwrap_or(username).to_string();
    let display = u["displayName"].as_str().unwrap_or(&name).to_string();
    Ok((id, name, display))
}

fn thumb(kind: &str, id: u64, size: &str) -> Option<String> {
    let v = get_json(&format!("{}/v1/users/{kind}?userIds={id}&size={size}&format=Png&isCircular=false", api("thumbnails"))).ok()?;
    let d = v["data"].get(0)?;
    if d["state"].as_str().map_or(false, |s| s != "Completed") {
        return None;
    }
    d["imageUrl"].as_str().filter(|s| !s.is_empty()).map(|s| s.to_string())
}

fn count(service: &str, path: String) -> Option<u64> {
    get_json(&format!("{}{path}", api(service))).ok()?["count"].as_u64()
}

fn fetch_profile(id: u64) -> Result<RobloxProfile, String> {
    let u = get_json(&format!("{}/v1/users/{id}", api("users")))?;
    if u["isBanned"].as_bool() == Some(true) {
        return Err("That Roblox account is banned".into());
    }
    let name = u["name"].as_str().ok_or("Roblox sent no username")?.to_string();
    Ok(RobloxProfile {
        id,
        display_name: u["displayName"].as_str().unwrap_or(&name).to_string(),
        name,
        description: u["description"].as_str().unwrap_or("").to_string(),
        created: u["created"].as_str().unwrap_or("").to_string(),
        verified_badge: u["hasVerifiedBadge"].as_bool().unwrap_or(false),
        friends: count("friends", format!("/v1/users/{id}/friends/count")),
        followers: count("friends", format!("/v1/users/{id}/followers/count")),
        following: count("friends", format!("/v1/users/{id}/followings/count")),
        headshot_url: thumb("avatar-headshot", id, "150x150"),
        avatar_url: thumb("avatar", id, "420x420"),
        verified_at: 0,
    })
}

/// Lower-case words only, so spacing, capitals and punctuation don't matter.
pub fn normalize(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn about_has_code(about: &str, phrase: &str) -> bool {
    let p = normalize(phrase);
    !p.is_empty() && normalize(about).contains(&p)
}

/// Friendly words that Roblox's text filter leaves alone.
const WORDS: &[&str] = &[
    "apple", "banana", "cherry", "orange", "lemon", "mango", "grape", "melon", "tiger", "panda", "koala", "otter",
    "eagle", "falcon", "dolphin", "turtle", "rabbit", "kitten", "puppy", "pony", "river", "ocean", "forest", "meadow",
    "mountain", "valley", "island", "desert", "cloud", "rainbow", "sunset", "thunder", "pencil", "rocket", "castle", "garden",
    "window", "button", "candle", "lantern", "blue", "green", "purple", "golden", "silver", "happy", "sunny", "quiet",
    "brave", "clever", "gentle", "jolly", "lucky", "swift", "bright", "cozy", "pizza", "cookie", "waffle", "pancake",
    "planet", "comet", "galaxy", "nebula",
];

pub fn new_phrase() -> String {
    let mut raw = [0u8; 6];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut raw);
    let words: Vec<&str> = raw.iter().map(|b| WORDS[*b as usize % WORDS.len()]).collect();
    format!("nexusworks {}", words.join(" "))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Decodes a PNG; `round` cuts it to a circle.
fn texture(bytes: &[u8], round: bool) -> Option<Texture2D> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let n = img.width().min(img.height()).clamp(16, 256);
    let img = image::imageops::resize(&img, n, n, image::imageops::FilterType::Triangle);
    let mut px = img.into_raw();
    if round {
        let c = n as f32 / 2.0 - 0.5;
        for y in 0..n {
            for x in 0..n {
                let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
                let a = (n as f32 / 2.0 - d).clamp(0.0, 1.0);
                let i = ((y * n + x) * 4 + 3) as usize;
                px[i] = (px[i] as f32 * a) as u8;
            }
        }
    }
    let t = Texture2D::from_rgba8(n as u16, n as u16, &px);
    t.set_filter(FilterMode::Linear);
    Some(t)
}

/// The Roblox mark: a tilted square with a square hole.
pub fn draw_roblox_mark(c: Vec2, r: f32, col: Color) {
    let quad = |half: f32, col: Color| {
        let (s, k) = (15f32.to_radians().sin(), 15f32.to_radians().cos());
        let p = |x: f32, y: f32| vec2(c.x + (x * k - y * s) * half, c.y + (x * s + y * k) * half);
        let (a, b, cc, d) = (p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0));
        draw_triangle(a, b, cc, col);
        draw_triangle(a, cc, d, col);
    };
    quad(r, col);
    quad(r * 0.3, Color::new(0.0, 0.0, 0.0, 0.0));
    // A real hole needs the background; a dark square reads the same at icon size.
    quad(r * 0.3, Theme::menu());
}

// ------------------------------------------------------------------ app

impl App {
    fn roblox_job(&mut self, what: &'static str, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        self.roblox.rx = Some(rx);
        self.roblox.busy = Some(what);
        self.roblox.status.clear();
    }

    /// Step 1: find the account and make a code for its About.
    pub fn roblox_start(&mut self, username: &str) {
        let u = username.trim().trim_start_matches('@').to_string();
        if u.is_empty() {
            return;
        }
        if !(3..=20).contains(&u.len()) || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            self.roblox.status = "Roblox usernames are 3-20 letters, numbers or _".into();
            self.roblox.status_ok = false;
            return;
        }
        self.roblox_job("Looking up", move || match lookup(&u) {
            Ok((id, name, display)) => Msg::Found(Pending { id, name, display, phrase: new_phrase(), headshot_url: thumb("avatar-headshot", id, "150x150") }),
            Err(e) => Msg::Failed(e),
        });
    }

    /// Step 2: is the code in the About yet?
    pub fn roblox_verify(&mut self) {
        let Some(p) = self.roblox.pending.clone() else { return };
        if self.roblox.busy.is_some() {
            return;
        }
        self.roblox_job("Checking your About", move || match fetch_profile(p.id) {
            Ok(mut prof) if about_has_code(&prof.description, &p.phrase) => {
                prof.verified_at = now();
                Msg::Verified(prof)
            }
            Ok(prof) if prof.description.contains("###") => Msg::NotYet("Roblox hid part of your About with ####. Tap New code for different words and try again.".into()),
            Ok(_) => Msg::NotYet("The code isn't in your About yet. Save it on Roblox, wait a few seconds, then Verify again.".into()),
            Err(e) => Msg::Failed(e),
        });
    }

    pub fn roblox_refresh(&mut self) {
        let Some(id) = self.roblox.profile.as_ref().map(|p| p.id) else { return };
        if self.roblox.busy.is_some() {
            return;
        }
        self.roblox_job("Refreshing", move || fetch_profile(id).map_or_else(Msg::Failed, Msg::Refreshed));
    }

    pub fn roblox_new_code(&mut self) {
        if let Some(p) = &mut self.roblox.pending {
            p.phrase = new_phrase();
            self.roblox.status.clear();
            self.save_prefs();
        }
    }

    pub fn roblox_cancel(&mut self) {
        self.roblox.pending = None;
        self.roblox.rx = None;
        self.roblox.busy = None;
        self.roblox.status.clear();
        self.save_prefs();
    }

    pub fn roblox_unlink(&mut self) {
        self.roblox.profile = None;
        self.roblox_cancel();
        self.toast("Roblox account unlinked");
    }

    pub fn roblox_badge(&self) -> Option<RobloxBadge> {
        self.roblox.profile.as_ref().map(|p| p.badge())
    }

    /// Background results and downloaded pictures.
    pub fn roblox_poll(&mut self) {
        let msg = self.roblox.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(m) = msg {
            self.roblox.rx = None;
            self.roblox.busy = None;
            match m {
                Msg::Found(p) => {
                    self.roblox.status.clear();
                    self.roblox.pending = Some(p);
                    self.save_prefs();
                }
                Msg::Verified(prof) => {
                    self.toast(format!("Roblox account linked: @{}", prof.name));
                    self.roblox.status = "Verified! You can take the code out of your About now.".into();
                    self.roblox.status_ok = true;
                    self.roblox.pending = None;
                    self.roblox.profile = Some(prof);
                    self.save_prefs();
                }
                Msg::Refreshed(mut prof) => {
                    if let Some(old) = &self.roblox.profile {
                        prof.verified_at = old.verified_at;
                    }
                    self.roblox.profile = Some(prof);
                    self.roblox.status = "Profile updated".into();
                    self.roblox.status_ok = true;
                    self.save_prefs();
                }
                Msg::NotYet(t) => {
                    self.roblox.status = t;
                    self.roblox.status_ok = false;
                }
                Msg::Failed(e) => {
                    self.roblox.status = e;
                    self.roblox.status_ok = false;
                }
            }
        }
        let mut got = Vec::new();
        if let Some(rx) = &self.roblox.img_rx {
            while let Ok(r) = rx.try_recv() {
                got.push(r);
            }
        }
        for (url, bytes) in got {
            let round = url.contains("#round");
            let t = bytes.and_then(|b| texture(&b, round)).map_or(Img::Failed, Img::Ready);
            self.roblox.imgs.insert(url, t);
        }
    }

    /// A picture from Roblox's image CDN (downloaded on first use).
    fn roblox_img(&mut self, url: &str, round: bool) -> Option<Texture2D> {
        let key = if round { format!("{url}#round") } else { url.to_string() };
        match self.roblox.imgs.get(&key) {
            Some(Img::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        if self.roblox.img_tx.is_none() {
            let (tx, rx) = channel();
            self.roblox.img_tx = Some(tx);
            self.roblox.img_rx = Some(rx);
        }
        let tx = self.roblox.img_tx.clone().unwrap();
        self.roblox.imgs.insert(key.clone(), Img::Loading);
        let url = url.to_string();
        std::thread::spawn(move || {
            let bytes = ureq::get(&url).timeout(Duration::from_secs(12)).call().ok().and_then(|r| {
                let mut b = Vec::new();
                std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 4_000_000), &mut b).ok()?;
                Some(b)
            });
            let _ = tx.send((key, bytes));
        });
        None
    }

    fn draw_img_or(&mut self, url: Option<&str>, r: Rect, round: bool, fallback: Color) {
        let tex = url.and_then(|u| self.roblox_img(u, round));
        match tex {
            Some(t) => draw_texture_ex(&t, r.x, r.y, WHITE, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() }),
            None if round => draw_circle(r.center().x, r.center().y, r.w / 2.0, fallback),
            None => round_rect(r, 8.0 * self.s(), fallback),
        }
    }

    /// A small round Roblox headshot for lists (or the mark while it loads).
    pub fn draw_roblox_head(&mut self, b: &RobloxBadge, c: Vec2, r: f32) {
        let url = if self.roblox.profile.as_ref().map(|p| p.id) == Some(b.id) {
            self.roblox.profile.as_ref().and_then(|p| p.headshot_url.clone())
        } else {
            None
        };
        match url {
            Some(u) => self.draw_img_or(Some(&u), Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0), true, hex(0x393b3d)),
            None => draw_roblox_mark(c, r * 0.7, hex(0xd8d8d8)),
        }
    }

    fn wrap(&self, text: &str, size: f32, w: f32) -> Vec<String> {
        let mut out = Vec::new();
        for para in text.lines() {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let t = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.fonts.width(&t, size) > w && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    line = word.to_string();
                } else {
                    line = t;
                }
            }
            out.push(line);
        }
        out
    }

    pub fn draw_roblox(&mut self) {
        let s = self.s();
        let fs = self.fs();
        let w = (480.0 * s).min(screen_width() - 12.0 * s);
        let h = (600.0 * s).min(screen_height() - 12.0 * s);
        let r = self.modal_box(w, h);
        round_rect(r, 8.0 * s, Theme::menu());
        round_rect_outline(r, 8.0 * s, 1.0, Theme::outline());
        draw_roblox_mark(vec2(r.x + 22.0 * s, r.y + 22.0 * s), 8.0 * s, Theme::text());
        self.fonts.draw("Roblox Account", r.x + 40.0 * s, r.y + 22.0 * s, fs * 1.05, Theme::text());
        let close = Rect::new(r.x + r.w - 40.0 * s, r.y + 6.0 * s, 32.0 * s, 32.0 * s);
        if self.button(close, "X", false) {
            self.modal = Modal::None;
            return;
        }
        let x = r.x + 16.0 * s;
        let tw = r.w - 32.0 * s;
        let rh = if self.mobile || self.ptr.touch { 34.0 } else { 30.0 } * s;
        let gap = 8.0 * s;
        let sc = self.modal_scroll_begin(r, 42.0 * s);
        let y_top = r.y + 52.0 * s;
        let mut y = y_top - sc;

        if let Some(p) = self.roblox.profile.clone() {
            // ---- linked: the profile
            let card = Rect::new(x, y, tw, 168.0 * s);
            round_rect(card, 10.0 * s, Theme::field());
            let av = Rect::new(card.x + 10.0 * s, card.y + 10.0 * s, 148.0 * s, 148.0 * s);
            round_rect(av, 8.0 * s, hex(0x393b3d));
            self.draw_img_or(p.avatar_url.as_deref(), av, false, hex(0x393b3d));
            let tx = av.x + av.w + 14.0 * s;
            let tw2 = card.x + card.w - tx - 10.0 * s;
            let mut ty = card.y + 24.0 * s;
            self.fonts.draw_fit(&p.display_name, tx, ty, fs * 1.35, tw2 - 22.0 * s, Theme::text());
            if p.verified_badge {
                let bx = tx + self.fonts.width(&p.display_name, fs * 1.35).min(tw2 - 22.0 * s) + 12.0 * s;
                draw_circle(bx, ty, 8.0 * s, hex(0x0080ff));
                draw_line(bx - 3.5 * s, ty, bx - 1.0 * s, ty + 3.0 * s, 2.0 * s, WHITE);
                draw_line(bx - 1.0 * s, ty + 3.0 * s, bx + 4.0 * s, ty - 3.0 * s, 2.0 * s, WHITE);
            }
            ty += 22.0 * s;
            self.fonts.draw_fit(&format!("@{}", p.name), tx, ty, fs, tw2, Theme::text_dim());
            ty += 22.0 * s;
            let joined = p.joined();
            if !joined.is_empty() {
                self.fonts.draw_fit(&format!("Joined {joined}"), tx, ty, fs * 0.88, tw2, Theme::text_dim());
                ty += 20.0 * s;
            }
            // Linked chip.
            let chip = Rect::new(tx, ty, (tw2).min(150.0 * s), 22.0 * s);
            round_rect(chip, 11.0 * s, with_alpha(hex(0x3ba55d), 0.22));
            draw_circle(chip.x + 12.0 * s, chip.center().y, 4.0 * s, hex(0x3ba55d));
            self.fonts.draw_fit("Linked & verified", chip.x + 22.0 * s, chip.center().y, fs * 0.82, chip.w - 28.0 * s, hex(0x6fd38f));
            ty += 34.0 * s;
            // Stats.
            let stats = [("Friends", p.friends), ("Followers", p.followers), ("Following", p.following)];
            let sw = tw2 / 3.0;
            for (i, (label, n)) in stats.iter().enumerate() {
                let sx = tx + i as f32 * sw;
                let v = n.map_or("-".to_string(), short_count);
                self.fonts.draw_fit(&v, sx, ty, fs * 1.15, sw - 4.0 * s, Theme::text());
                self.fonts.draw_fit(label, sx, ty + 18.0 * s, fs * 0.78, sw - 4.0 * s, Theme::text_dim());
            }
            y += card.h + gap * 1.5;

            self.fonts.draw("About", x, y + 8.0 * s, fs * 0.9, Theme::active());
            y += 22.0 * s;
            let about = if p.description.trim().is_empty() { "(empty)".to_string() } else { p.description.clone() };
            let lines = self.wrap(&about, fs * 0.92, tw - 20.0 * s);
            let shown: Vec<String> = lines.into_iter().take(8).collect();
            let ab = Rect::new(x, y, tw, shown.len() as f32 * 19.0 * s + 14.0 * s);
            round_rect(ab, 6.0 * s, Theme::field());
            for (i, l) in shown.iter().enumerate() {
                self.fonts.draw(l, x + 10.0 * s, y + 16.0 * s + i as f32 * 19.0 * s, fs * 0.92, Theme::text());
            }
            y += ab.h + gap;
            self.fonts.draw_fit(&format!("User ID {}", p.id), x, y + 8.0 * s, fs * 0.8, tw, Theme::text_dim());
            y += 24.0 * s;

            let third = (tw - 2.0 * gap) / 3.0;
            if self.button(Rect::new(x, y, third, rh), "Open profile", true) && !crate::account::open_url(&p.profile_url()) {
                crate::clip::copy(&p.profile_url());
                self.toast("Profile link copied");
            }
            let busy = self.roblox.busy;
            if self.button(Rect::new(x + third + gap, y, third, rh), if busy.is_some() { "Refreshing..." } else { "Refresh" }, false) {
                self.roblox_refresh();
            }
            if self.button(Rect::new(x + 2.0 * (third + gap), y, third, rh), "Unlink", false) {
                self.roblox_unlink();
            }
            y += rh + gap;
        } else if let Some(p) = self.roblox.pending.clone() {
            // ---- step 2: put the code in the About
            let hr = 22.0 * s;
            self.draw_img_or(p.headshot_url.as_deref(), Rect::new(x, y, hr * 2.0, hr * 2.0), true, hex(0x393b3d));
            self.fonts.draw_fit(&p.display, x + hr * 2.0 + 12.0 * s, y + 13.0 * s, fs * 1.1, tw - 150.0 * s, Theme::text());
            self.fonts.draw_fit(&format!("@{}", p.name), x + hr * 2.0 + 12.0 * s, y + 32.0 * s, fs * 0.88, tw - 150.0 * s, Theme::text_dim());
            if self.button(Rect::new(x + tw - 96.0 * s, y + 6.0 * s, 96.0 * s, rh), "Not me", false) {
                self.roblox_cancel();
                return self.modal_scroll_end(0.0);
            }
            y += hr * 2.0 + gap * 2.0;
            self.fonts.draw("1. Copy this code", x, y + 8.0 * s, fs, Theme::text());
            y += 22.0 * s;
            let lines = self.wrap(&p.phrase, fs * 1.1, tw - 24.0 * s);
            let cb = Rect::new(x, y, tw, lines.len() as f32 * 24.0 * s + 18.0 * s);
            round_rect(cb, 8.0 * s, Theme::field());
            round_rect_outline(cb, 8.0 * s, 1.5 * s, Theme::accent());
            for (i, l) in lines.iter().enumerate() {
                self.fonts.draw_centered(l, cb.center().x, y + 21.0 * s + i as f32 * 24.0 * s, fs * 1.1, WHITE);
            }
            y += cb.h + gap;
            let half = (tw - gap) / 2.0;
            if self.button(Rect::new(x, y, half, rh), "Copy code", true) {
                crate::clip::copy(&p.phrase);
                self.toast("Code copied - paste it in your Roblox About");
            }
            if self.button(Rect::new(x + half + gap, y, half, rh), "New code", false) {
                self.roblox_new_code();
            }
            y += rh + gap * 2.0;
            self.fonts.draw("2. Paste it in your Roblox About and save", x, y + 8.0 * s, fs, Theme::text());
            y += 20.0 * s;
            for l in self.wrap("On Roblox: your profile > About > the pencil (Edit). Paste the code anywhere in it, then Save.", fs * 0.86, tw) {
                self.fonts.draw(&l, x, y + 8.0 * s, fs * 0.86, Theme::text_dim());
                y += 18.0 * s;
            }
            y += 4.0 * s;
            if self.button(Rect::new(x, y, tw, rh), "Open my Roblox profile", false) && !crate::account::open_url(&profile_url(p.id)) {
                crate::clip::copy(&profile_url(p.id));
                self.toast("Profile link copied");
            }
            y += rh + gap * 2.0;
            self.fonts.draw("3. Come back and verify", x, y + 8.0 * s, fs, Theme::text());
            y += 22.0 * s;
            let busy = self.roblox.busy;
            let vr = Rect::new(x, y, tw, rh + 8.0 * s);
            round_rect(vr, 6.0 * s, if busy.is_some() { hex(0x3a6d4a) } else if self.hover(vr) { hex(0x43b968) } else { hex(0x3ba55d) });
            let label = match busy {
                Some(b) => format!("{b}{}", ".".repeat(1 + (get_time() * 2.0) as usize % 3)),
                None => "Verify".to_string(),
            };
            self.fonts.draw_centered(&label, vr.center().x, vr.center().y, fs * 1.1, WHITE);
            if self.click(vr) {
                self.roblox_verify();
            }
            y += vr.h + gap;
        } else {
            // ---- step 1: who are you on Roblox?
            for l in self.wrap("Link your Roblox account to show your Roblox profile in NexusWorks and to other players in Team Create.", fs, tw) {
                self.fonts.draw(&l, x, y + 8.0 * s, fs, Theme::text());
                y += 20.0 * s;
            }
            y += gap;
            for l in self.wrap("You never type your Roblox password here. Instead you put a short code in your profile's About, and NexusWorks checks it's there.", fs * 0.88, tw) {
                self.fonts.draw(&l, x, y + 8.0 * s, fs * 0.88, Theme::text_dim());
                y += 18.0 * s;
            }
            y += gap * 2.0;
            let br = Rect::new(x, y, tw, rh + 10.0 * s);
            let busy = self.roblox.busy;
            round_rect(br, 6.0 * s, if self.hover(br) { hex(0x3a3d41) } else { hex(0x2b2d30) });
            round_rect_outline(br, 6.0 * s, 1.0, hex(0x4a4d52));
            draw_roblox_mark(vec2(br.x + 22.0 * s, br.center().y), 8.0 * s, WHITE);
            let label = match busy {
                Some(b) => format!("{b}{}", ".".repeat(1 + (get_time() * 2.0) as usize % 3)),
                None => "Connect Roblox account".to_string(),
            };
            self.fonts.draw_centered(&label, br.center().x, br.center().y, fs * 1.05, WHITE);
            if self.click(br) && busy.is_none() {
                self.begin_text(TextPurpose::RobloxUser, String::new());
                return self.modal_scroll_end(0.0);
            }
            y += br.h + gap;
        }

        if !self.roblox.status.is_empty() {
            let col = if self.roblox.status_ok { hex(0x6fd38f) } else { hex(0xf0a35a) };
            for l in self.wrap(&self.roblox.status.clone(), fs * 0.9, tw) {
                self.fonts.draw(&l, x, y + 9.0 * s, fs * 0.9, col);
                y += 19.0 * s;
            }
        }
        y += gap;
        self.modal_scroll_end(y - (y_top - sc) + 10.0 * s);
    }

    pub fn mcp_roblox(&mut self, c: &Value) -> Result<Value, String> {
        match c.get("op").and_then(|v| v.as_str()).unwrap_or("status") {
            "status" => {}
            "start" | "link" => {
                let u = c.get("username").and_then(|v| v.as_str()).ok_or("start needs username")?;
                self.roblox.profile = None;
                self.roblox_start(u);
            }
            "verify" => self.roblox_verify(),
            "new_code" => self.roblox_new_code(),
            "refresh" => self.roblox_refresh(),
            "cancel" => self.roblox_cancel(),
            "unlink" => self.roblox_unlink(),
            "open" => self.modal = Modal::Roblox,
            o => return Err(format!("unknown op \"{o}\" (status, start, verify, new_code, refresh, cancel, unlink, open)")),
        }
        Ok(json!({
            "linked": self.roblox.profile.is_some(),
            "profile": self.roblox.profile,
            "pending": self.roblox.pending.as_ref().map(|p| json!({"id": p.id, "name": p.name, "display": p.display, "code": p.phrase})),
            "busy": self.roblox.busy,
            "status": self.roblox.status,
            "hint": "start looks the username up and makes a code; the user puts it in their Roblox profile About and saves; then verify (results arrive a moment later: call status)",
        }))
    }
}

/// 1234 -> "1.2K".
pub fn short_count(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1}K", n as f64 / 1000.0).replace(".0K", "K"),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

/// Saved with the preferences.
#[derive(Serialize, Deserialize, Default)]
pub struct RobloxPrefs {
    #[serde(default)]
    pub profile: Option<RobloxProfile>,
    #[serde(default)]
    pub pending: Option<Pending>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let p = new_phrase();
        assert!(p.starts_with("nexusworks "));
        assert_eq!(p.split(' ').count(), 7);
        assert!(!p.chars().any(|c| c.is_ascii_digit()));
        assert!(about_has_code(&format!("hi I build games!\n{}\nfollow me", p.to_uppercase()), &p));
        assert!(about_has_code("NexusWorks:  apple, tiger river.", "nexusworks apple tiger river"));
        assert!(!about_has_code("nexusworks apple tiger", "nexusworks apple tiger river"));
        assert!(!about_has_code("anything", ""));
        assert_eq!(short_count(950), "950");
        assert_eq!(short_count(12_300), "12.3K");
        assert_eq!(short_count(2_000_000), "2M");
        let prof = RobloxProfile { created: "2014-03-09T18:21:00.123Z".into(), ..Default::default() };
        assert_eq!(prof.joined(), "March 2014");
    }
}
