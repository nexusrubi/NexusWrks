//! "Log in with Discord": a NexusWorks account for multiplayer.
//!
//! The login goes through the relay server (`relay/`, which holds the Discord app
//! secret): the app opens `SERVER/auth/login?s=SESSION` in the browser, the player
//! approves on Discord, and the app picks up a signed token from `/auth/poll`.
//! Tokens are Ed25519-signed by the server, so a host checks who joined offline
//! with the server's public key (`/auth/key`).

use crate::app::App;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

pub const DISCORD_BLURPLE: u32 = 0x5865f2;
pub const HTTP_PORT: u16 = 9882;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct DiscordUser {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

impl DiscordUser {
    pub fn avatar_url(&self) -> String {
        match &self.avatar {
            Some(h) if !h.is_empty() => format!("https://cdn.discordapp.com/avatars/{}/{}.png?size=64", self.id, h),
            _ => {
                let n = self.id.parse::<u64>().map(|v| (v >> 22) % 6).unwrap_or(0);
                format!("https://cdn.discordapp.com/embed/avatars/{n}.png")
            }
        }
    }
}

enum LoginMsg {
    Done { token: String, user: DiscordUser, key: String },
    Failed(String),
}

pub struct LoginJob {
    pub url: String,
    cancel: Arc<AtomicBool>,
    rx: Receiver<LoginMsg>,
}

enum Avatar {
    Loading,
    Ready(Texture2D),
    Failed,
}

#[derive(Default)]
pub struct Account {
    pub user: Option<DiscordUser>,
    pub token: String,
    /// Login server as typed (blank: the relay's address on port 9882).
    pub server: String,
    /// The login server's public key (base64url), to check other players' tokens.
    pub key: String,
    pub key_iss: String,
    pub require_login: bool,
    pub login: Option<LoginJob>,
    avatars: HashMap<String, Avatar>,
    avatar_rx: Option<Receiver<(String, Option<Vec<u8>>)>>,
    avatar_tx: Option<std::sync::mpsc::Sender<(String, Option<Vec<u8>>)>>,
    key_rx: Option<Receiver<Option<(String, String)>>>,
}

// ------------------------------------------------------------------ helpers

pub fn b64u_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Checks a token's signature, issuer and expiry. Returns who it belongs to.
pub fn verify_token(token: &str, key_b64: &str, iss: &str) -> Option<DiscordUser> {
    let (p, s) = token.split_once('.')?;
    let key = b64u_decode(key_b64)?;
    let sig = b64u_decode(s)?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(p.as_bytes(), &sig).ok()?;
    let v: Value = serde_json::from_slice(&b64u_decode(p)?).ok()?;
    if !iss.is_empty() && v["iss"].as_str() != Some(iss) {
        return None;
    }
    if v["exp"].as_u64().unwrap_or(0) < now() {
        return None;
    }
    Some(DiscordUser {
        id: v["id"].as_str()?.to_string(),
        name: v["name"].as_str().unwrap_or("Discord user").chars().take(32).collect(),
        avatar: v["avatar"].as_str().map(|s| s.to_string()),
    })
}

fn http_get_json(url: &str) -> Result<Value, String> {
    let r = ureq::get(url).timeout(Duration::from_secs(10)).call().map_err(|e| match e {
        ureq::Error::Status(c, _) => format!("the login server answered HTTP {c}"),
        e => format!("can't reach the login server ({e})"),
    })?;
    let t = r.into_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&t).map_err(|_| "the login server sent something odd - is it a NexusWorks relay?".to_string())
}

fn fetch_key(server: &str) -> Result<(String, String), String> {
    let v = http_get_json(&format!("{server}/auth/key"))?;
    let key = v["key"].as_str().ok_or("the login server has no key (is Discord login turned on there?)")?;
    Ok((key.to_string(), v["iss"].as_str().unwrap_or("").to_string()))
}

/// Opens a web page in the system browser.
pub fn open_url(url: &str) -> bool {
    #[cfg(target_os = "android")]
    return android_open(url);
    #[cfg(target_os = "ios")]
    return ios_open(url);
    #[cfg(target_os = "macos")]
    return std::process::Command::new("open").arg(url).spawn().is_ok();
    #[cfg(target_os = "windows")]
    return std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn().is_ok();
    #[cfg(all(unix, not(any(target_os = "android", target_os = "ios", target_os = "macos"))))]
    return std::process::Command::new("xdg-open").arg(url).spawn().is_ok();
    #[allow(unreachable_code)]
    false
}

#[cfg(target_os = "android")]
fn android_open(url: &str) -> bool {
    use macroquad::miniquad::native::android::{self, ndk_sys};
    use std::ffi::CString;
    unsafe {
        let env = android::attach_jni_env();
        let activity = *std::ptr::addr_of!(android::ACTIVITY);
        if env.is_null() || activity.is_null() {
            return false;
        }
        let new_string = (**env).NewStringUTF.unwrap();
        let find_class = (**env).FindClass.unwrap();
        let get_static = (**env).GetStaticMethodID.unwrap();
        let call_static = (**env).CallStaticObjectMethod.unwrap();
        let exception_check = (**env).ExceptionCheck.unwrap();
        let exception_clear = (**env).ExceptionClear.unwrap();
        let Ok(curl) = CString::new(url) else { return false };
        let jurl = new_string(env, curl.as_ptr());
        let uri_class = find_class(env, c"android/net/Uri".as_ptr());
        let parse = get_static(env, uri_class, c"parse".as_ptr(), c"(Ljava/lang/String;)Landroid/net/Uri;".as_ptr());
        let uri: ndk_sys::jobject = call_static(env, uri_class, parse, jurl);
        let action = new_string(env, c"android.intent.action.VIEW".as_ptr());
        let intent = macroquad::miniquad::new_object!(env, "android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", action, uri);
        // FLAG_ACTIVITY_NEW_TASK
        let _ = macroquad::miniquad::call_object_method!(env, intent, "addFlags", "(I)Landroid/content/Intent;", 0x1000_0000 as ndk_sys::jint);
        macroquad::miniquad::call_void_method!(env, activity, "startActivity", "(Landroid/content/Intent;)V", intent);
        if exception_check(env) != 0 {
            exception_clear(env);
            return false;
        }
        true
    }
}

#[cfg(target_os = "ios")]
fn ios_open(url: &str) -> bool {
    use std::ffi::{c_char, c_void, CString};
    type Id = *mut c_void;
    type Sel = *const c_void;
    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }
    let Ok(c) = CString::new(url) else { return false };
    unsafe {
        let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let send_ptr: extern "C" fn(Id, Sel, *const c_char) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let send_id: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let send_open: extern "C" fn(Id, Sel, Id, Id, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let ns_string = objc_getClass(c"NSString".as_ptr());
        let ns_url = objc_getClass(c"NSURL".as_ptr());
        let ns_dict = objc_getClass(c"NSDictionary".as_ptr());
        let app_class = objc_getClass(c"UIApplication".as_ptr());
        if ns_string.is_null() || ns_url.is_null() || app_class.is_null() || ns_dict.is_null() {
            return false;
        }
        let s = send_ptr(ns_string, sel_registerName(c"stringWithUTF8String:".as_ptr()), c.as_ptr());
        let u = send_id(ns_url, sel_registerName(c"URLWithString:".as_ptr()), s);
        let app = send0(app_class, sel_registerName(c"sharedApplication".as_ptr()));
        let opts = send0(ns_dict, sel_registerName(c"dictionary".as_ptr()));
        if u.is_null() || app.is_null() {
            return false;
        }
        send_open(app, sel_registerName(c"openURL:options:completionHandler:".as_ptr()), u, opts, std::ptr::null_mut());
        true
    }
}

/// Decodes a PNG into a round avatar texture.
fn avatar_texture(bytes: &[u8]) -> Option<Texture2D> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let img = image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Triangle);
    let mut px = img.into_raw();
    for y in 0..64 {
        for x in 0..64 {
            let d = ((x as f32 - 31.5).powi(2) + (y as f32 - 31.5).powi(2)).sqrt();
            let a = (32.0 - d).clamp(0.0, 1.0);
            let i = (y * 64 + x) * 4 + 3;
            px[i] = (px[i] as f32 * a) as u8;
        }
    }
    let t = Texture2D::from_rgba8(64, 64, &px);
    t.set_filter(FilterMode::Linear);
    Some(t)
}

// ------------------------------------------------------------------ app

impl App {
    /// Where to log in: the typed server, else the relay's host on port 9882.
    pub fn login_server(&self) -> String {
        let s = self.account.server.trim().trim_end_matches('/');
        if !s.is_empty() {
            return if s.starts_with("http://") || s.starts_with("https://") { s.to_string() } else { format!("http://{s}") };
        }
        let relay = self.relay_addr.trim();
        if relay.is_empty() || crate::wslink::is_ws(relay) {
            return String::new();
        }
        let host = match relay.rsplit_once(':') {
            Some((h, p)) if p.parse::<u16>().is_ok() => h,
            _ => relay,
        };
        format!("http://{host}:{HTTP_PORT}")
    }

    pub fn account_name(&self) -> Option<String> {
        self.account.user.as_ref().map(|u| u.name.clone())
    }

    pub fn account_login(&mut self) -> Result<String, String> {
        let server = self.login_server();
        if server.is_empty() {
            return Err("Set a relay or login server first (Multiplayer > More options > Relay)".into());
        }
        self.account_cancel();
        let mut raw = [0u8; 16];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut raw).map_err(|_| "no randomness")?;
        let session: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("{server}/auth/login?s={session}");
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let c2 = cancel.clone();
        std::thread::spawn(move || {
            // The player has a few minutes to approve in the browser.
            let poll = format!("{server}/auth/poll?s={session}");
            let mut fails = 0;
            for _ in 0..150 {
                std::thread::sleep(Duration::from_secs(2));
                if c2.load(Ordering::Relaxed) {
                    return;
                }
                match http_get_json(&poll) {
                    Ok(v) if v["status"] == "done" => {
                        let token = v["token"].as_str().unwrap_or("").to_string();
                        let r = fetch_key(&server).and_then(|(key, iss)| {
                            let user = verify_token(&token, &key, &iss).ok_or("the login server's token didn't check out")?;
                            Ok(LoginMsg::Done { token: token.clone(), user, key })
                        });
                        let _ = tx.send(r.unwrap_or_else(|e: String| LoginMsg::Failed(e)));
                        return;
                    }
                    Ok(_) => fails = 0,
                    Err(e) => {
                        fails += 1;
                        if fails >= 5 {
                            let _ = tx.send(LoginMsg::Failed(e));
                            return;
                        }
                    }
                }
            }
            let _ = tx.send(LoginMsg::Failed("Login timed out - try again".into()));
        });
        if !open_url(&url) {
            self.toast("Open the login link in your browser (Copy link)");
        }
        self.account.login = Some(LoginJob { url: url.clone(), cancel, rx });
        Ok(url)
    }

    pub fn account_cancel(&mut self) {
        if let Some(j) = self.account.login.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn account_logout(&mut self) {
        self.account_cancel();
        self.account.user = None;
        self.account.token.clear();
        self.save_prefs();
        self.toast("Logged out of Discord");
    }

    /// Background work: login result, server key, avatars.
    pub fn account_poll(&mut self) {
        let mut done = None;
        if let Some(j) = &self.account.login {
            if let Ok(m) = j.rx.try_recv() {
                done = Some(m);
            }
        }
        if let Some(m) = done {
            self.account.login = None;
            match m {
                LoginMsg::Done { token, user, key } => {
                    self.toast(format!("Logged in with Discord as {}", user.name));
                    self.account.key_iss = token.split_once('.').and_then(|(p, _)| b64u_decode(p)).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["iss"].as_str().map(|s| s.to_string())).unwrap_or_default();
                    self.account.user = Some(user);
                    self.account.token = token;
                    self.account.key = key;
                    self.save_prefs();
                }
                LoginMsg::Failed(e) => self.toast(format!("Discord login failed: {e}")),
            }
        }
        if let Some(rx) = &self.account.key_rx {
            if let Ok(r) = rx.try_recv() {
                self.account.key_rx = None;
                if let Some((k, iss)) = r {
                    self.account.key = k;
                    self.account.key_iss = iss;
                    self.save_prefs();
                }
            }
        }
        let mut got = Vec::new();
        if let Some(rx) = &self.account.avatar_rx {
            while let Ok(r) = rx.try_recv() {
                got.push(r);
            }
        }
        for (id, bytes) in got {
            let a = bytes.and_then(|b| avatar_texture(&b)).map_or(Avatar::Failed, Avatar::Ready);
            self.account.avatars.insert(id, a);
        }
        // Our own token expired?
        if self.account.user.is_some() && !self.account.key.is_empty() && verify_token(&self.account.token, &self.account.key, "").is_none() {
            self.account.user = None;
            self.account.token.clear();
            self.toast("Your Discord login expired - log in again");
        }
    }

    /// Fetches the login server's key in the background (hosts need it).
    pub fn account_fetch_key(&mut self) {
        let server = self.login_server();
        if server.is_empty() || self.account.key_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_key(&server).ok());
        });
        self.account.key_rx = Some(rx);
    }

    /// Who a joining player's token says they are (None: guest).
    pub fn account_verify(&self, token: &str) -> Option<DiscordUser> {
        if token.is_empty() || self.account.key.is_empty() {
            return None;
        }
        verify_token(token, &self.account.key, &self.account.key_iss)
    }

    /// The user's round avatar (downloaded on first use).
    pub fn avatar(&mut self, u: &DiscordUser) -> Option<Texture2D> {
        match self.account.avatars.get(&u.id) {
            Some(Avatar::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        if self.account.avatar_tx.is_none() {
            let (tx, rx) = channel();
            self.account.avatar_tx = Some(tx);
            self.account.avatar_rx = Some(rx);
        }
        let tx = self.account.avatar_tx.clone().unwrap();
        let (id, url) = (u.id.clone(), u.avatar_url());
        self.account.avatars.insert(id.clone(), Avatar::Loading);
        std::thread::spawn(move || {
            let bytes = ureq::get(&url).timeout(Duration::from_secs(10)).call().ok().and_then(|r| {
                let mut b = Vec::new();
                std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 2_000_000), &mut b).ok()?;
                Some(b)
            });
            let _ = tx.send((id, bytes));
        });
        None
    }

    /// Draws a Discord user's avatar (or a coloured circle while it loads).
    pub fn draw_avatar(&mut self, u: Option<&DiscordUser>, c: Vec2, r: f32, fallback: Color) {
        let tex = u.and_then(|u| self.avatar(u));
        match tex {
            Some(t) => draw_texture_ex(&t, c.x - r, c.y - r, WHITE, DrawTextureParams { dest_size: Some(vec2(r * 2.0, r * 2.0)), ..Default::default() }),
            None => draw_circle(c.x, c.y, r, fallback),
        }
    }

    pub fn mcp_account(&mut self, c: &Value) -> Result<Value, String> {
        if let Some(s) = c.get("server").and_then(|v| v.as_str()) {
            self.account.server = s.trim().to_string();
            self.save_prefs();
        }
        if let Some(b) = c.get("require_login").and_then(|v| v.as_bool()) {
            self.account.require_login = b;
            self.save_prefs();
        }
        let mut url = None;
        match c.get("op").and_then(|v| v.as_str()).unwrap_or("status") {
            "login" => url = Some(self.account_login()?),
            "logout" => self.account_logout(),
            "cancel" => self.account_cancel(),
            "status" => {}
            o => return Err(format!("unknown op \"{o}\" (status, login, logout, cancel)")),
        }
        Ok(serde_json::json!({
            "logged_in": self.account.user.is_some(),
            "user": self.account.user,
            "login_server": self.login_server(),
            "waiting_for_browser": self.account.login.is_some(),
            "login_url": url.or_else(|| self.account.login.as_ref().map(|j| j.url.clone())),
            "require_login": self.account.require_login,
            "hint": "login opens the user's browser at login_url; they approve on Discord and the app logs in by itself",
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn b64u(data: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut s = String::new();
        for c in data.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..c.len() + 1 {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        s
    }

    #[test]
    fn tokens() {
        let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let k = Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
        let payload = serde_json::json!({"id": "80351110224678912", "name": "Nelly", "avatar": "abc", "iss": "http://x", "exp": now() + 100});
        let p = b64u(payload.to_string().as_bytes());
        let t = format!("{p}.{}", b64u(k.sign(p.as_bytes()).as_ref()));
        let key = b64u(k.public_key().as_ref());
        let u = verify_token(&t, &key, "http://x").unwrap();
        assert_eq!(u.name, "Nelly");
        assert!(u.avatar_url().contains("/avatars/80351110224678912/abc.png"));
        assert!(verify_token(&t, &key, "http://other").is_none());
        let forged = format!("{}.{}", b64u(payload.to_string().replace("Nelly", "Admin").as_bytes()), t.split_once('.').unwrap().1);
        assert!(verify_token(&forged, &key, "").is_none());
        assert_eq!(b64u_decode("aGVsbG8").unwrap(), b"hello");
    }
}
