//! "Log in with Discord" for NexusWorks.
//!
//! The app opens `PUBLIC_URL/auth/login?s=SESSION` in the browser (SESSION is a
//! random secret the app made). The relay sends the browser to Discord, Discord
//! sends it back to `/auth/callback`, the relay looks up the Discord user and
//! signs a NexusWorks token with its Ed25519 key. The app picks the token up from
//! `/auth/poll?s=SESSION`. Hosts check tokens offline with the key from `/auth/key`.
//!
//! Environment: DISCORD_CLIENT_ID, DISCORD_CLIENT_SECRET, PUBLIC_URL (as people
//! reach this server, e.g. https://relay.example.com), HTTP_PORT (default 9882),
//! NEXUS_KEY_FILE (default nexus-relay-key.pk8).

use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TOKEN_DAYS: u64 = 30;
const SESSION_TTL: Duration = Duration::from_secs(600);

enum Session {
    Pending(Instant),
    Done(Instant, Value),
}

pub struct Auth {
    client_id: String,
    client_secret: String,
    public_url: String,
    key: Ed25519KeyPair,
    sessions: Mutex<HashMap<String, Session>>,
}

pub fn b64u(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::with_capacity(data.len() * 4 / 3 + 3);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..c.len() + 1 {
            s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn unpct(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load_key(path: &str) -> Ed25519KeyPair {
    if let Ok(b) = std::fs::read(path) {
        if let Ok(k) = Ed25519KeyPair::from_pkcs8(&b) {
            return k;
        }
    }
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).expect("generate key");
    if let Err(e) = std::fs::write(path, doc.as_ref()) {
        eprintln!("warning: couldn't save the signing key to {path} ({e}); logins end when the relay restarts");
    } else {
        println!("made a new signing key: {path}");
    }
    Ed25519KeyPair::from_pkcs8(doc.as_ref()).expect("key")
}

impl Auth {
    /// None when Discord login isn't configured.
    pub fn from_env() -> Option<Arc<Auth>> {
        let client_id = std::env::var("DISCORD_CLIENT_ID").ok().filter(|s| !s.is_empty())?;
        let Some(client_secret) = std::env::var("DISCORD_CLIENT_SECRET").ok().filter(|s| !s.is_empty()) else {
            eprintln!("DISCORD_CLIENT_ID is set but DISCORD_CLIENT_SECRET isn't - Discord login is off");
            return None;
        };
        let port = http_port();
        let public_url = std::env::var("PUBLIC_URL").unwrap_or_else(|_| format!("http://localhost:{port}")).trim_end_matches('/').to_string();
        let key = load_key(&std::env::var("NEXUS_KEY_FILE").unwrap_or_else(|_| "nexus-relay-key.pk8".into()));
        Some(Arc::new(Auth { client_id, client_secret, public_url, key, sessions: Mutex::new(HashMap::new()) }))
    }

    fn redirect_uri(&self) -> String {
        format!("{}/auth/callback", self.public_url)
    }

    pub fn sign(&self, user: &Value) -> String {
        let t = now();
        let payload = json!({
            "id": user["id"], "name": user["name"], "avatar": user["avatar"],
            "iss": self.public_url, "iat": t, "exp": t + TOKEN_DAYS * 86400,
        });
        let p = b64u(payload.to_string().as_bytes());
        let sig = self.key.sign(p.as_bytes());
        format!("{p}.{}", b64u(sig.as_ref()))
    }

    fn discord_user(&self, code: &str) -> Result<Value, String> {
        // DISCORD_API lets tests use a stand-in for Discord.
        let api = std::env::var("DISCORD_API").unwrap_or_else(|_| "https://discord.com/api".into());
        let tok: Value = ureq::post(&format!("{api}/oauth2/token"))
            .timeout(Duration::from_secs(15))
            .send_form(&[
                ("client_id", &self.client_id),
                ("client_secret", &self.client_secret),
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.redirect_uri()),
            ])
            .map_err(|e| format!("Discord refused the login ({e})"))?
            .into_string()
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or("Discord sent a bad answer")?;
        let access = tok["access_token"].as_str().ok_or("Discord sent no access token")?;
        let u: Value = ureq::get(&format!("{api}/users/@me"))
            .set("Authorization", &format!("Bearer {access}"))
            .timeout(Duration::from_secs(15))
            .call()
            .map_err(|e| format!("Couldn't read the Discord account ({e})"))?
            .into_string()
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or("Discord sent a bad answer")?;
        let id = u["id"].as_str().ok_or("no user id")?.to_string();
        let name = u["global_name"].as_str().filter(|s| !s.is_empty()).or(u["username"].as_str()).unwrap_or("Discord user");
        Ok(json!({ "id": id, "name": name.chars().take(32).collect::<String>(), "username": u["username"], "avatar": u["avatar"] }))
    }

    fn handle(&self, path: &str, q: &HashMap<String, String>) -> (u16, &'static str, String, Option<String>) {
        let valid_session = |s: &str| s.len() >= 16 && s.len() <= 64 && s.chars().all(|c| c.is_ascii_hexdigit());
        let page = |title: &str, body: &str| {
            format!(
                "<!doctype html><meta name=viewport content='width=device-width'><title>NexusWorks</title>\
                 <body style='font-family:system-ui;background:#1d1d1f;color:#eee;text-align:center;padding:12vh 6vw'>\
                 <h1 style='color:#7289da'>{}</h1><p style='font-size:1.2em'>{}</p></body>",
                html_escape(title),
                body
            )
        };
        {
            let mut s = self.sessions.lock().unwrap();
            s.retain(|_, v| match v {
                Session::Pending(t) | Session::Done(t, _) => t.elapsed() < SESSION_TTL,
            });
        }
        match path {
            "/auth/key" => (200, "application/json", json!({ "key": b64u(self.key.public_key().as_ref()), "iss": self.public_url }).to_string(), None),
            "/auth/login" => {
                let s = q.get("s").cloned().unwrap_or_default();
                if !valid_session(&s) {
                    return (400, "text/html", page("Login link is broken", "Go back to NexusWorks and tap Log in with Discord again."), None);
                }
                let mut ss = self.sessions.lock().unwrap();
                if ss.len() > 10000 {
                    return (503, "text/html", page("Busy", "Try again in a minute."), None);
                }
                ss.entry(s.clone()).or_insert(Session::Pending(Instant::now()));
                let url = format!(
                    "https://discord.com/oauth2/authorize?client_id={}&response_type=code&scope=identify&prompt=none&redirect_uri={}&state={}",
                    pct(&self.client_id),
                    pct(&self.redirect_uri()),
                    pct(&s)
                );
                (302, "text/plain", String::new(), Some(url))
            }
            "/auth/callback" => {
                let s = q.get("state").cloned().unwrap_or_default();
                if q.contains_key("error") {
                    self.sessions.lock().unwrap().remove(&s);
                    return (200, "text/html", page("Login cancelled", "You can close this page."), None);
                }
                let pending = matches!(self.sessions.lock().unwrap().get(&s), Some(Session::Pending(_)));
                if !pending {
                    return (400, "text/html", page("This login expired", "Go back to NexusWorks and try again."), None);
                }
                match self.discord_user(q.get("code").map(|s| s.as_str()).unwrap_or("")) {
                    Ok(user) => {
                        let token = self.sign(&user);
                        let name = user["name"].as_str().unwrap_or("").to_string();
                        self.sessions.lock().unwrap().insert(s, Session::Done(Instant::now(), json!({ "token": token, "user": user })));
                        println!("login: {name}");
                        (200, "text/html", page(&format!("Hi {name}!"), "You're logged in. Go back to NexusWorks - this page can be closed."), None)
                    }
                    Err(e) => {
                        self.sessions.lock().unwrap().remove(&s);
                        (502, "text/html", page("Login failed", &html_escape(&e)), None)
                    }
                }
            }
            "/auth/poll" => {
                let s = q.get("s").cloned().unwrap_or_default();
                let mut ss = self.sessions.lock().unwrap();
                match ss.get(&s) {
                    Some(Session::Done(..)) => {
                        let Some(Session::Done(_, v)) = ss.remove(&s) else { unreachable!() };
                        let mut v = v;
                        v["status"] = json!("done");
                        (200, "application/json", v.to_string(), None)
                    }
                    Some(Session::Pending(_)) => (200, "application/json", json!({"status": "pending"}).to_string(), None),
                    None => (200, "application/json", json!({"status": "waiting"}).to_string(), None),
                }
            }
            "/" => (200, "text/plain", "nexus-relay: NexusWorks multiplayer relay and Discord login\n".into(), None),
            _ => (404, "text/plain", "not found\n".into(), None),
        }
    }
}

pub fn http_port() -> u16 {
    std::env::var("HTTP_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(9882)
}

fn serve(mut s: TcpStream, auth: &Auth) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if buf.len() > 16 * 1024 {
            return;
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next().unwrap_or("");
    let mut parts = line.split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let q: HashMap<String, String> = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (unpct(k), unpct(v))).collect();
    let (code, ctype, body, location) = if method == "GET" { auth.handle(path, &q) } else { (405, "text/plain", "GET only\n".into(), None) };
    let reason = match code {
        200 => "OK",
        302 => "Found",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let mut resp = format!("HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n", body.len());
    if let Some(l) = location {
        resp.push_str(&format!("Location: {l}\r\n"));
    }
    resp.push_str("\r\n");
    resp.push_str(&body);
    let _ = s.write_all(resp.as_bytes());
}

pub fn run(auth: Arc<Auth>) {
    let port = http_port();
    let l = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Discord login: can't listen on port {port}: {e}");
            return;
        }
    };
    println!("Discord login on port {port} - add {} as a Redirect in the Discord Developer Portal", auth.redirect_uri());
    for s in l.incoming().flatten() {
        let a = auth.clone();
        std::thread::spawn(move || serve(s, &a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64_and_pct() {
        assert_eq!(b64u(b"hello"), "aGVsbG8");
        assert_eq!(b64u(b"ab"), "YWI");
        assert_eq!(pct("https://a.b/c d"), "https%3A%2F%2Fa.b%2Fc%20d");
        assert_eq!(unpct("a%20b+c"), "a b c");
    }

    #[test]
    fn tokens_verify() {
        let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let auth = Auth { client_id: "1".into(), client_secret: "x".into(), public_url: "http://x".into(), key: Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap(), sessions: Mutex::new(HashMap::new()) };
        let t = auth.sign(&json!({"id": "42", "name": "Sam", "avatar": null}));
        let (p, s) = t.split_once('.').unwrap();
        assert!(!p.is_empty() && !s.is_empty());
        let (code, _, _, loc) = auth.handle("/auth/login", &[("s".to_string(), "0123456789abcdef0123".to_string())].into_iter().collect());
        assert_eq!(code, 302);
        assert!(loc.unwrap().contains("state=0123456789abcdef0123"));
    }
}
