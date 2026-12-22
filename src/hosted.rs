//! Hosted MCP: connects this device to the RuBlender AI relay on Cloudflare
//! (https://rublender-mcp.x382.workers.dev) so ChatGPT, Claude,
//! Gemini, Grok or any MCP app can drive Zalinius from anywhere, phone or PC.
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

pub const DEFAULT_RELAY: &str = "https://rublender-mcp.x382.workers.dev";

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
    /// When the app last ran a frame. Phones pause the app in the background:
    /// then jobs are queued (they run when it comes back) instead of failing.
    pub last_frame: Option<std::time::Instant>,
    /// The scene as RuBlender sees it, kept for answering inspect while paused.
    pub snapshot: Option<Value>,
    pub snapshot_dirty: bool,
    /// Names of things queued while the app was paused.
    pub queued: Vec<String>,
    /// AI jobs that failed (counted for notifications) and the last error.
    pub jobs_failed: u64,
    pub last_error: String,
    /// When the last AI job arrived.
    pub last_job: Option<std::time::Instant>,
    /// Recent AI tasks (newest last), saved in ai_tasks.json so they survive restarts.
    pub tasks: std::collections::VecDeque<Task>,
    /// Results of recent relay jobs by id: a job sent again (lost answer, network
    /// retry) gets the same answer instead of being done twice.
    done: std::collections::VecDeque<(String, Value)>,
    /// Job being run right now.
    pub current: Option<String>,
    /// The phone app is in the background (jobs run, but nothing can be drawn).
    pub in_background: bool,
}

/// One AI job, as the AI tasks list shows it.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Task {
    pub id: String,
    pub what: String,
    /// running, done, failed, queued, interrupted, repeat
    pub status: String,
    #[serde(default)]
    pub steps: usize,
    #[serde(default)]
    pub failed: usize,
    #[serde(default)]
    pub error: String,
    /// Unix seconds.
    pub at: u64,
    #[serde(default)]
    pub ms: u64,
}

const MAX_TASKS: usize = 60;

fn tasks_path() -> std::path::PathBuf {
    crate::files::docs_dir().join("ai_tasks.json")
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Shared {
    /// Loads the saved task list (jobs cut short by a closed app show as interrupted).
    pub fn load_tasks(&mut self) {
        let Ok(t) = std::fs::read_to_string(tasks_path()) else { return };
        let Ok(mut v) = serde_json::from_str::<std::collections::VecDeque<Task>>(&t) else { return };
        for t in &mut v {
            if t.status == "running" {
                t.status = "interrupted".into();
            }
        }
        self.tasks = v;
    }

    fn save_tasks(&self) {
        if let Ok(j) = serde_json::to_string(&self.tasks) {
            let p = tasks_path();
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, j).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }

    fn task_start(&mut self, id: &str, what: String) {
        self.tasks.push_back(Task { id: id.to_string(), what, status: "running".into(), steps: 0, failed: 0, error: String::new(), at: unix_now(), ms: 0 });
        while self.tasks.len() > MAX_TASKS {
            self.tasks.pop_front();
        }
        self.current = Some(id.to_string());
        self.last_job = Some(std::time::Instant::now());
    }

    fn task_end(&mut self, id: &str, result: &Value, started: std::time::Instant) {
        let (status, steps, failed, error) = summarize(result);
        if status == "failed" || failed > 0 {
            self.jobs_failed += 1;
            self.last_error = error.clone();
        }
        if let Some(t) = self.tasks.iter_mut().rev().find(|t| t.id == id) {
            t.status = status;
            t.steps = steps;
            t.failed = failed;
            t.error = error.chars().take(200).collect();
            t.ms = started.elapsed().as_millis() as u64;
        }
        self.current = None;
        self.last_job = Some(std::time::Instant::now());
        self.save_tasks();
    }

    /// Clears the task list (Clear button).
    pub fn clear_tasks(&mut self) {
        self.tasks.clear();
        self.save_tasks();
    }
}

/// A one-line description of a relay job for the task list.
fn describe(args: &Value) -> String {
    let one = |a: &Value| -> String {
        let act = a["action"].as_str().unwrap_or("command");
        match a.get("name").or(a.get("type")).or(a.get("prefab")).and_then(|n| n.as_str()) {
            Some(n) => format!("{act} {n}"),
            None => act.to_string(),
        }
    };
    if args["action"] == "batch" {
        let ops = args["operations"].as_array().map_or(&[][..], |v| v.as_slice());
        let first: Vec<String> = ops.iter().take(3).map(one).collect();
        format!("{} steps: {}{}", ops.len(), first.join(", "), if ops.len() > 3 { ", ..." } else { "" })
    } else {
        one(args)
    }
}

/// (status, steps, failed steps, error) of a job result.
fn summarize(r: &Value) -> (String, usize, usize, String) {
    if r["ok"] == false {
        return ("failed".into(), 0, 1, r["error"].as_str().unwrap_or("error").to_string());
    }
    let failed = r["failed"].as_array().map_or(0, |a| a.len());
    let steps = r["operations"].as_u64().map(|n| n as usize).unwrap_or_else(|| r["results"].as_array().map_or(1, |a| a.len().max(1)));
    let err = r["failed"][0]["error"].as_str().unwrap_or("").to_string();
    let queued = r.get("queued").is_some() || r["results"].as_array().map_or(false, |a| a.iter().any(|x| x.get("queued").is_some()));
    (if queued { "queued" } else if failed > 0 { "partly done" } else { "done" }.into(), steps, failed, err)
}

/// Records a background save in the task list.
pub fn note_saved(shared: &Arc<Mutex<Shared>>, name: &str) {
    let mut s = shared.lock().unwrap();
    s.tasks.push_back(Task { id: format!("save-{}", unix_now()), what: format!("Saved \"{name}\" (app in the background)"), status: "done".into(), steps: 0, failed: 0, error: String::new(), at: unix_now(), ms: 0 });
    while s.tasks.len() > MAX_TASKS {
        s.tasks.pop_front();
    }
    s.save_tasks();
}

impl Shared {
    fn app_awake(&self) -> bool {
        self.last_frame.map_or(false, |t| t.elapsed() < Duration::from_millis(1500))
    }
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
            s.snapshot_dirty = true;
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
        Err(e) => {
            let e = e.to_string();
            let why = if e.contains("dns") || e.contains("resolve") || e.contains("lookup") {
                "the address doesn't exist (check the Worker is deployed)"
            } else if e.contains("timed out") || e.contains("Timeout") {
                "it took too long to answer"
            } else if e.contains("certificate") || e.contains("tls") || e.contains("TLS") {
                "a secure connection failed (check the phone's date and time)"
            } else {
                "no internet, or the server is offline"
            };
            return Err(format!("Can't reach the AI server: {why} - retrying"));
        }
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
                    set(&shared, e.to_string(), false);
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
                    let key = match &id {
                        Value::String(s) => s.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    // A job seen before (its answer was lost on the way): answer again, don't redo it.
                    let cached = if key.is_empty() { None } else { shared.lock().unwrap().done.iter().find(|(k, _)| *k == key).map(|(_, r)| r.clone()) };
                    let result = match cached {
                        Some(r) => r,
                        None => {
                            let started = std::time::Instant::now();
                            let tid = if key.is_empty() { format!("job-{}", unix_now()) } else { key.clone() };
                            shared.lock().unwrap().task_start(&tid, describe(&job["args"]));
                            let r = run_job(&job["args"], &tx, &shared);
                            let mut sh = shared.lock().unwrap();
                            sh.task_end(&tid, &r, started);
                            sh.jobs_done += 1;
                            if !key.is_empty() {
                                sh.done.push_back((key.clone(), r.clone()));
                                while sh.done.len() > 64 {
                                    sh.done.pop_front();
                                }
                            }
                            r
                        }
                    };
                    // Network hiccup: try the answer again before giving up (the relay
                    // would otherwise send the job again, which the cache above handles).
                    let body = json!({"id": id, "result": result});
                    for attempt in 0..3 {
                        match post(&format!("{base}/resolve/{}", session.token), Some(&session.owner), &body) {
                            Ok((c, _)) if c < 500 => break,
                            _ => std::thread::sleep(Duration::from_millis(300 * (attempt + 1))),
                        }
                    }
                    // Busy: look again straight away (AIs send bursts of commands).
                    wait = Duration::from_millis(30);
                    last_job = std::time::Instant::now();
                    continue;
                }
                // Stay quick for a while after the AI was active (it usually sends
                // the next command within seconds), then ease off to save requests.
                let quiet = last_job.elapsed();
                // The relay checks for an answer once a second: answering within that second
                // saves a whole second per AI call, so stay quick while the AI is working.
                let cap = if quiet < Duration::from_secs(300) { 60 } else if quiet < Duration::from_secs(900) { 200 } else { 400 };
                wait = (wait + Duration::from_millis(20)).min(Duration::from_millis(cap));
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

/// Calls a Zalinius MCP tool on the main thread and returns its text/image result.
/// If the app is paused (phone in the background), edits stay queued and run
/// when it comes back; the AI gets `queued: true` instead of a time-out.
fn call(tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>, tool: &str, args: Value) -> Result<Value, String> {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let (rtx, rrx) = std::sync::mpsc::channel();
    tx.send(Request { msg, reply: rtx }).map_err(|_| "Zalinius is closing".to_string())?;
    let start = std::time::Instant::now();
    let v = loop {
        match rrx.recv_timeout(Duration::from_millis(200)) {
            Ok(v) => break v,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("Zalinius is closing".into()),
            Err(_) => {
                let awake = shared.lock().unwrap().app_awake();
                if (!awake && start.elapsed() > Duration::from_millis(800)) || start.elapsed() > Duration::from_secs(120) {
                    // The request stays in the app's queue and runs when it is opened again.
                    return Ok(json!({"ok": true, "queued": true}));
                }
            }
        }
    };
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

const PAUSED: &str = "Zalinius is in the background on the phone, so this was queued: it is saved and appears in the scene as soon as the app is opened. Keep building; nothing needs to be sent again.";

fn awake(shared: &Arc<Mutex<Shared>>) -> bool {
    shared.lock().unwrap().app_awake()
}

fn screenshot(tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>) -> Result<Value, String> {
    if !awake(shared) || shared.lock().unwrap().in_background {
        return Ok(json!({"ok": true, "paused": true, "note": "Zalinius is in the background, so no picture can be taken right now. Use inspect to check the scene; queued edits appear when the app is opened."}));
    }
    let v = call(tx, shared, "scene_screenshot", json!({"max_width": 640}))?;
    if v.get("queued").is_some() {
        return Ok(json!({"ok": true, "paused": true, "note": "Zalinius went to the background before the picture was taken."}));
    }
    let b64 = v["image"].as_str().ok_or("no image")?;
    // The relay passes results on as text, so keep it small: JPEG.
    let png = crate::mcp::unbase64(b64).ok_or("bad image")?;
    let img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgb8();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 70).encode_image(&img).map_err(|e| e.to_string())?;
    Ok(json!({"ok": true, "width": img.width(), "height": img.height(), "image": format!("data:image/jpeg;base64,{}", crate::mcp::base64(&jpg))}))
}

fn inspect(tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>, op: &Value) -> Result<Value, String> {
    if !awake(shared) {
        // Answer from the last picture of the scene, plus what is waiting.
        let sh = shared.lock().unwrap();
        let mut snap = sh.snapshot.clone().unwrap_or_else(|| json!({"objects": []}));
        if let Some(n) = op.get("name").and_then(|v| v.as_str()) {
            let hit = snap["objects"].as_array().and_then(|a| a.iter().find(|o| o["name"] == n).cloned());
            let gh = snap["groups"].as_array().and_then(|a| a.iter().find(|o| o["name"] == n).cloned());
            if let Some(o) = hit.or(gh) {
                return Ok(o);
            }
            if sh.queued.iter().any(|q| q == n) {
                return Ok(json!({"name": n, "queued": true, "note": PAUSED}));
            }
            return Err(format!("No object named \"{n}\" (Zalinius is in the background; queued: {})", sh.queued.join(", ")));
        }
        crate::rublender::compact_scene(&mut snap);
        snap["paused"] = json!(true);
        snap["queued"] = json!(sh.queued);
        snap["note"] = json!(PAUSED);
        return Ok(snap);
    }
    if let Some(n) = op.get("name").and_then(|v| v.as_str()) {
        let o = call(tx, shared, "scene_inspect", json!({"name": n}))?;
        if o.get("group").is_some() {
            return Ok(o);
        }
        let r = rublender::inspect_to_rb(&json!({"objects": [o]}));
        return Ok(r["objects"][0].clone());
    }
    let mut r = rublender::inspect_to_rb(&call(tx, shared, "scene_inspect", json!({}))?);
    rublender::compact_scene(&mut r);
    Ok(r)
}

fn run_cmds(tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>, cmds: Vec<Value>) -> Result<Value, String> {
    if cmds.is_empty() {
        return Ok(json!({"ok": true}));
    }
    let names: Vec<String> = cmds.iter().filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(String::from)).collect();
    let r = call(tx, shared, "scene_batch", json!({"commands": cmds}))?;
    let mut sh = shared.lock().unwrap();
    if r.get("queued").is_some() {
        for n in names {
            if !sh.queued.contains(&n) {
                sh.queued.push(n);
            }
        }
    } else {
        sh.queued.clear();
    }
    sh.snapshot_dirty = true;
    Ok(r)
}

/// One relay job: a scene_command (or `action: batch`) in RuBlender terms.
pub fn run_job(args: &Value, tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>) -> Value {
    let res = if args["action"] == "batch" {
        run_batch(args["operations"].as_array().cloned().unwrap_or_default(), tx, shared)
    } else {
        run_one(args, tx, shared)
    };
    match res {
        Ok(v) => v,
        Err(e) => json!({"ok": false, "error": e}),
    }
}

fn run_one(op: &Value, tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>) -> Result<Value, String> {
    match rublender::translate(op)? {
        Step::Inspect => inspect(tx, shared, op),
        Step::Screenshot => screenshot(tx, shared),
        Step::Cmds(c) => {
            let first = c.iter().find_map(|v| v.get("name").cloned());
            let r = run_cmds(tx, shared, c)?;
            if r.get("queued").is_some() {
                return Ok(json!({"ok": true, "name": first, "queued": true, "note": PAUSED}));
            }
            let mut results = r["results"].as_array().cloned().unwrap_or_default();
            let name = results.iter().find_map(|v| ["created", "name", "object"].iter().find_map(|k| v.get(*k).filter(|n| n.is_string()).cloned()));
            for v in &mut results {
                slim(v);
            }
            let mut out = json!({"ok": true, "name": name, "results": results});
            if matches!(op["action"].as_str(), Some("create" | "transform" | "material" | "duplicate" | "mesh")) {
                // Each call costs over a second on the relay: a car part by part takes minutes.
                out["tip"] = json!("Faster: send all the remaining parts in ONE scene_batch (up to 500 operations); Zalinius adds 300 parts in well under a second. Before building by hand, use a ready-made prefab if one fits (one operation each): House, Room, Sports Car, Truck, Bus, Airplane, Helicopter, Boat, Rocket, Train, Person, Robot, Dog, Cat, Horse, Skyscraper, Road, Castle, Mountain, Campfire... (inspect lists them all).");
            }
            Ok(out)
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
/// one Zalinius batch, so a failure rolls that part back.
fn run_batch(ops: Vec<Value>, tx: &Sender<Request>, shared: &Arc<Mutex<Shared>>) -> Result<Value, String> {
    let mut results = Vec::new();
    // (operation index, command) waiting to go to the app as one batch.
    let mut pending: Vec<(usize, Value)> = Vec::new();
    // Bad operations are skipped and reported; the rest of the build still happens,
    // so the AI only resends the few it got wrong instead of the whole thing.
    let mut failed: Vec<Value> = Vec::new();
    // Every translated command, to spot builds made only of plain boxes.
    let mut sent: Vec<Value> = Vec::new();
    let flush = |pending: &mut Vec<(usize, Value)>, results: &mut Vec<Value>, failed: &mut Vec<Value>| -> Result<(), String> {
        if pending.is_empty() {
            return Ok(());
        }
        let (idx, cmds): (Vec<usize>, Vec<Value>) = std::mem::take(pending).into_iter().unzip();
        let n = cmds.len();
        let r = run_cmds(tx, shared, cmds)?;
        if r.get("queued").is_some() {
            results.push(json!({"ok": true, "queued": n, "note": PAUSED}));
            return Ok(());
        }
        let mut bad = 0;
        for f in r["failed"].as_array().into_iter().flatten() {
            let op = f["command"].as_u64().and_then(|c| idx.get(c as usize)).copied();
            failed.push(json!({"operation": op, "action": f["action"], "error": f["error"]}));
            bad += 1;
        }
        results.push(json!({"ok": bad == 0, "applied": n - bad}));
        Ok(())
    };
    for (i, op) in ops.iter().enumerate() {
        let step = match rublender::translate(op) {
            Ok(s) => s,
            Err(e) => {
                failed.push(json!({"operation": i, "action": op["action"], "error": e}));
                continue;
            }
        };
        match step {
            Step::Cmds(c) => {
                sent.extend(c.iter().cloned());
                pending.extend(c.into_iter().map(|c| (i, c)));
            }
            Step::Inspect => {
                flush(&mut pending, &mut results, &mut failed)?;
                results.push(inspect(tx, shared, op)?);
            }
            Step::Screenshot => {
                flush(&mut pending, &mut results, &mut failed)?;
                results.push(screenshot(tx, shared)?);
            }
        }
    }
    flush(&mut pending, &mut results, &mut failed)?;
    let mut out = json!({"ok": failed.is_empty(), "operations": ops.len(), "results": results});
    if let Some(t) = crate::buildtips::primitive_tip(&sent) {
        out["build_tip"] = json!(t);
    }
    if !failed.is_empty() {
        out["note"] = json!(format!("{} of {} operations worked and were kept. Send only the failed ones again, fixed.", ops.len() - failed.len().min(ops.len()), ops.len()));
        out["failed"] = json!(failed);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_app_queues_instead_of_failing() {
        // The app never answers (as when a phone has it in the background).
        let (tx, rx) = std::sync::mpsc::channel::<Request>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        shared.lock().unwrap().snapshot = Some(json!({"objects": [{"name": "Body"}]}));
        let r = run_job(&json!({"action": "create", "shape": "Cube", "name": "Wheel"}), &tx, &shared);
        assert_eq!(r["ok"], true);
        assert_eq!(r["queued"], true);
        // The edit is still waiting for the app, so it runs when the app comes back.
        assert!(rx.try_recv().is_ok());
        let i = run_job(&json!({"action": "inspect"}), &tx, &shared);
        assert_eq!(i["paused"], true);
        assert_eq!(i["queued"], json!(["Wheel"]));
        assert_eq!(run_job(&json!({"action": "inspect", "name": "Body"}), &tx, &shared)["name"], "Body");
        assert_eq!(run_job(&json!({"action": "screenshot"}), &tx, &shared)["paused"], true);
    }
}
