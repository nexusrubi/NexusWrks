//! Hosted MCP: connects this device to the RuBlender AI relay on Cloudflare
//! (https://rublender-mcp.roblenderstudio.workers.dev) so ChatGPT, Claude,
//! Gemini, Grok or any MCP app can drive NexusWorks from anywhere, phone or PC.
//!
//! Pairing: `POST /session` gives a private AI link (`/mcp/<token>`) and an
//! owner key only this device knows. The app then asks `POST /poll/<token>` for
//! work, runs it, and answers with `POST /resolve/<token>`. The relay speaks
//! RuBlender's tool schema; `rublender.rs` translates it.

use crate::mcp::Request;
use crate::rublender::{self, Step};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_RELAY: &str = "https://rublender-mcp.roblenderstudio.workers.dev";

#[derive(Clone, Default)]
pub struct Session {
    pub token: String,
    pub owner: String,
    pub link: String,
}

#[derive(Default)]
pub struct Shared {
    pub status: String,
    pub online: bool,
    /// A new session the worker made (the app saves it).
    pub new_session: Option<Session>,
    pub jobs_done: u64,
}

pub struct Hosted {
    pub on: bool,
    /// Relay address as typed (blank: the RuBlender relay).
    pub relay: String,
    pub session: Session,
    pub shared: Arc<Mutex<Shared>>,
    pub rx: Option<Receiver<Request>>,
    stop: Option<Arc<AtomicBool>>,
}

impl Default for Hosted {
    fn default() -> Self {
        Hosted { on: false, relay: String::new(), session: Session::default(), shared: Arc::new(Mutex::new(Shared::default())), rx: None, stop: None }
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        if let Some(s) = &self.stop {
            s.store(true, Ordering::Relaxed);
        }
    }
}

impl Hosted {
    pub fn base(&self) -> String {
        let r = self.relay.trim().trim_end_matches('/');
        let r = r.strip_suffix("/mcp").unwrap_or(r);
        if r.is_empty() {
            DEFAULT_RELAY.to_string()
        } else if r.starts_with("http://") || r.starts_with("https://") {
            r.to_string()
        } else {
            format!("https://{r}")
        }
    }

    pub fn running(&self) -> bool {
        self.stop.is_some()
    }

    pub fn status(&self) -> (String, bool) {
        let s = self.shared.lock().unwrap();
        (s.status.clone(), s.online)
    }

    /// Starts (or restarts) the background connection.
    pub fn start(&mut self) {
        self.stop_worker();
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let base = self.base();
        let session = self.session.clone();
        let shared = self.shared.clone();
        {
            let mut s = shared.lock().unwrap();
            s.status = "Connecting...".into();
            s.online = false;
        }
        let st = stop.clone();
        std::thread::spawn(move || worker(base, session, shared, tx, st));
        self.rx = Some(rx);
        self.stop = Some(stop);
    }

    pub fn stop_worker(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        self.rx = None;
        let mut s = self.shared.lock().unwrap();
        s.online = false;
        s.status = "Off".into();
    }
}

// ------------------------------------------------------------------ worker thread

fn set(shared: &Arc<Mutex<Shared>>, status: impl Into<String>, online: bool) {
    let mut s = shared.lock().unwrap();
    s.status = status.into();
    s.online = online;
}

fn post(url: &str, owner: Option<&str>, body: &Value) -> Result<(u16, Value), String> {
    let mut req = ureq::post(url).timeout(Duration::from_secs(20)).set("Content-Type", "application/json");
    if let Some(o) = owner {
        req = req.set("Authorization", &format!("Bearer {o}"));
    }
    let (code, text) = match req.send_string(&body.to_string()) {
        Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
        Err(ureq::Error::Status(c, r)) => (c, r.into_string().unwrap_or_default()),
        Err(e) => return Err(format!("can't reach the relay ({e})")),
    };
    Ok((code, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

fn new_session(base: &str) -> Result<Session, String> {
    let (code, v) = post(&format!("{base}/session"), None, &json!({}))?;
    if code != 200 {
        return Err(format!("the relay answered HTTP {code}"));
    }
    let token = v["token"].as_str().ok_or("the relay sent no token")?.to_string();
    let owner = v["owner"].as_str().ok_or("the relay sent no owner key")?.to_string();
    let link = v["endpoint"].as_str().map(|s| s.to_string()).unwrap_or_else(|| format!("{base}/mcp/{token}"));
    Ok(Session { token, owner, link })
}

fn worker(base: String, mut session: Session, shared: Arc<Mutex<Shared>>, tx: Sender<Request>, stop: Arc<AtomicBool>) {
    let mut wait = Duration::from_millis(250);
    let mut fails = 0u32;
    // Starts "recently active": someone who just switched the link on is about to use it.
    let mut last_job = std::time::Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if session.token.is_empty() {
            match new_session(&base) {
                Ok(s) => {
                    session = s.clone();
                    shared.lock().unwrap().new_session = Some(s);
                }
                Err(e) => {
                    set(&shared, format!("Can't pair: {e}"), false);
                    sleep_unless(&stop, Duration::from_secs(5));
                    continue;
                }
            }
        }
        let poll = post(&format!("{base}/poll/{}", session.token), Some(&session.owner), &json!({}));
        match poll {
            Ok((200, v)) => {
                fails = 0;
                set(&shared, "Connected - AI apps can reach this device", true);
                if let Some(job) = v.get("pending").filter(|j| !j.is_null()) {
                    let id = job["id"].clone();
                    let result = run_job(&job["args"], &tx);
                    let _ = post(&format!("{base}/resolve/{}", session.token), Some(&session.owner), &json!({"id": id, "result": result}));
                    shared.lock().unwrap().jobs_done += 1;
                    // Busy: look again straight away (AIs send bursts of commands).
                    wait = Duration::from_millis(100);
                    last_job = std::time::Instant::now();
                    continue;
                }
                // Stay quick for a while after the AI was active (it usually sends
                // the next command within seconds), then ease off to save requests.
                let quiet = last_job.elapsed();
                let cap = if quiet < Duration::from_secs(90) { 250 } else if quiet < Duration::from_secs(600) { 600 } else { 1000 };
                wait = (wait + Duration::from_millis(50)).min(Duration::from_millis(cap));
            }
            Ok((401 | 403 | 404, _)) => {
                // The relay forgot this link (expired or revoked): make a new one.
                set(&shared, "The old link expired - making a new one", false);
                session = Session::default();
                continue;
            }
            Ok((code, _)) => {
                fails += 1;
                set(&shared, format!("The relay answered HTTP {code}"), false);
            }
            Err(e) => {
                fails += 1;
                set(&shared, format!("Offline: {e}"), false);
            }
        }
        let backoff = if fails > 0 { Duration::from_secs((2u64 << fails.min(4)).min(30)) } else { wait };
        sleep_unless(&stop, backoff);
    }
}

fn sleep_unless(stop: &AtomicBool, d: Duration) {
    let step = Duration::from_millis(100);
    let mut t = Duration::ZERO;
    while t < d && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(step);
        t += step;
    }
}

// ------------------------------------------------------------------ running a job

/// Calls a NexusWorks MCP tool on the main thread and returns its text/image result.
fn call(tx: &Sender<Request>, tool: &str, args: Value) -> Result<Value, String> {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let reply = crate::mcp::dispatch(&msg, tx).map_err(|_| "NexusWorks is closing".to_string())?.ok_or("no reply")?;
    let v: Value = serde_json::from_str(&reply).map_err(|e| e.to_string())?;
    if let Some(e) = v.get("error") {
        return Err(e["message"].as_str().unwrap_or("error").to_string());
    }
    let r = &v["result"];
    let content = r["content"].as_array().cloned().unwrap_or_default();
    if r["isError"].as_bool() == Some(true) {
        let t: Vec<&str> = content.iter().filter_map(|c| c["text"].as_str()).collect();
        return Err(t.join(" "));
    }
    if let Some(img) = content.iter().find(|c| c["type"] == "image") {
        return Ok(json!({"image": img["data"], "mime": img["mimeType"]}));
    }
    let text = content.iter().find_map(|c| c["text"].as_str()).unwrap_or("{}");
    Ok(serde_json::from_str(text).unwrap_or_else(|_| json!(text)))
}

fn screenshot(tx: &Sender<Request>) -> Result<Value, String> {
    let v = call(tx, "scene_screenshot", json!({"max_width": 640}))?;
    let b64 = v["image"].as_str().ok_or("no image")?;
    // The relay passes results on as text, so keep it small: JPEG.
    let png = crate::mcp::unbase64(b64).ok_or("bad image")?;
    let img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgb8();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 70).encode_image(&img).map_err(|e| e.to_string())?;
    Ok(json!({"ok": true, "width": img.width(), "height": img.height(), "image": format!("data:image/jpeg;base64,{}", crate::mcp::base64(&jpg))}))
}

fn inspect(tx: &Sender<Request>, op: &Value) -> Result<Value, String> {
    if let Some(n) = op.get("name").and_then(|v| v.as_str()) {
        let o = call(tx, "scene_inspect", json!({"name": n}))?;
        if o.get("group").is_some() {
            return Ok(o);
        }
        let r = rublender::inspect_to_rb(&json!({"objects": [o]}));
        return Ok(r["objects"][0].clone());
    }
    Ok(rublender::inspect_to_rb(&call(tx, "scene_inspect", json!({}))?))
}

fn run_cmds(tx: &Sender<Request>, cmds: Vec<Value>) -> Result<Value, String> {
    if cmds.is_empty() {
        return Ok(json!({"ok": true}));
    }
    call(tx, "scene_batch", json!({"commands": cmds}))
}

/// One relay job: a scene_command (or `action: batch`) in RuBlender terms.
pub fn run_job(args: &Value, tx: &Sender<Request>) -> Value {
    let res = if args["action"] == "batch" {
        run_batch(args["operations"].as_array().cloned().unwrap_or_default(), tx)
    } else {
        run_one(args, tx)
    };
    match res {
        Ok(v) => v,
        Err(e) => json!({"ok": false, "error": e}),
    }
}

fn run_one(op: &Value, tx: &Sender<Request>) -> Result<Value, String> {
    match rublender::translate(op)? {
        Step::Inspect => inspect(tx, op),
        Step::Screenshot => screenshot(tx),
        Step::Cmds(c) => {
            let r = run_cmds(tx, c)?;
            let mut results = r["results"].as_array().cloned().unwrap_or_default();
            let name = results.iter().find_map(|v| ["created", "name", "object"].iter().find_map(|k| v.get(*k).filter(|n| n.is_string()).cloned()));
            for v in &mut results {
                slim(v);
            }
            Ok(json!({"ok": true, "name": name, "results": results}))
        }
    }
}

/// Drops long index/vertex lists from a result: the AI asked for an edit, not a mesh dump.
fn slim(v: &mut Value) {
    if let Some(m) = v.as_object_mut() {
        m.retain(|_, x| !x.as_array().map_or(false, |a| a.len() > 24));
    }
}

/// Runs the operations in order; edits between inspect/screenshot steps go in
/// one NexusWorks batch, so a failure rolls that part back.
fn run_batch(ops: Vec<Value>, tx: &Sender<Request>) -> Result<Value, String> {
    let mut results = Vec::new();
    let mut pending: Vec<Value> = Vec::new();
    let flush = |pending: &mut Vec<Value>, results: &mut Vec<Value>| -> Result<(), String> {
        if !pending.is_empty() {
            let r = run_cmds(tx, std::mem::take(pending))?;
            results.push(json!({"ok": true, "applied": r["results"].as_array().map_or(0, |a| a.len())}));
        }
        Ok(())
    };
    for (i, op) in ops.iter().enumerate() {
        let step = rublender::translate(op).map_err(|e| format!("operation {i} ({}): {e}", op["action"].as_str().unwrap_or("?")))?;
        match step {
            Step::Cmds(c) => pending.extend(c),
            Step::Inspect => {
                flush(&mut pending, &mut results)?;
                results.push(inspect(tx, op)?);
            }
            Step::Screenshot => {
                flush(&mut pending, &mut results)?;
                results.push(screenshot(tx)?);
            }
        }
    }
    flush(&mut pending, &mut results)?;
    Ok(json!({"ok": true, "operations": ops.len(), "results": results}))
}
