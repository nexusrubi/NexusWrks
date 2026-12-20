//! Background AI building: AI apps keep building while NexusWorks is not on screen.
//!
//! Phones stop drawing an app that is in the background, and NexusWorks did all its
//! work (AI jobs included) while drawing. Now:
//! - Android: the event loop keeps calling `update()` while the app is minimized
//!   (macroquad's `UPDATE_HOOK`, vendor/macroquad), and that runs AI jobs. A
//!   foreground service (`NexusBuildService.java`) with a notification keeps the
//!   process alive and the CPU awake while an AI is building.
//! - iOS: a background task (`beginBackgroundTask`) gives the app extra time after it
//!   leaves the screen, and AI jobs run on the main thread through GCD during it.
//!   iOS ends that time after about 30 seconds; before then NexusWorks saves, ends the
//!   task cleanly and sends a notification. Jobs that arrive later are kept by the
//!   relay and run as soon as the app is opened (nothing is lost or done twice).
//! Nothing here draws: jobs that need the GPU (screenshots, renders, texture paint)
//! answer with a clear message while the app is in the background.

use crate::app::App;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::time::{Duration, Instant};

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
static IN_FRAME: AtomicBool = AtomicBool::new(false);
/// Milliseconds since START when the app last drew a frame.
static LAST_DRAW: AtomicU64 = AtomicU64::new(0);
/// Whether background work is wanted (an AI link is on).
static WANTED: AtomicBool = AtomicBool::new(false);

fn start() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
    start().elapsed().as_millis() as u64
}

/// Actions that need the GPU or the screen, refused while the app is in the background.
pub const NEEDS_SCREEN: &[&str] = &[
    "render", "paint", "texture", "import_image", "image", "game", "play_game", "simulate", "playtest", "play_sound", "sound", "account", "login", "discord", "window",
];

/// Gives the background runner the app (lives for the whole run) and installs the hooks.
pub fn register(app: &mut App) {
    start();
    APP.store(app as *mut App, Ordering::SeqCst);
    unsafe {
        *std::ptr::addr_of_mut!(macroquad::UPDATE_HOOK) = Some(update_hook);
    }
    #[cfg(target_os = "ios")]
    ios::spawn_pump();
}

/// The app, for the main loop. Never called while a background tick runs (same thread).
#[allow(clippy::mut_from_ref)]
pub fn app() -> &'static mut App {
    unsafe { &mut *APP.load(Ordering::SeqCst) }
}

pub fn frame_begin() {
    IN_FRAME.store(true, Ordering::SeqCst);
    LAST_DRAW.store(now_ms(), Ordering::SeqCst);
}

pub fn frame_end() {
    LAST_DRAW.store(now_ms(), Ordering::SeqCst);
    IN_FRAME.store(false, Ordering::SeqCst);
}

pub fn set_wanted(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
}

/// True once the app has stopped drawing (phone app in the background).
pub fn in_background() -> bool {
    now_ms().saturating_sub(LAST_DRAW.load(Ordering::SeqCst)) > 1000 && LAST_DRAW.load(Ordering::SeqCst) > 0
}

/// One round of background work, on the thread that runs the app.
fn tick() {
    if IN_FRAME.load(Ordering::SeqCst) || !in_background() {
        return;
    }
    let p = APP.load(Ordering::SeqCst);
    if p.is_null() {
        return;
    }
    IN_FRAME.store(true, Ordering::SeqCst);
    let app = unsafe { &mut *p };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.background_tick()));
    IN_FRAME.store(false, Ordering::SeqCst);
}

/// Called by macroquad at the start of every event-loop update.
fn update_hook() {
    if !in_background() {
        return;
    }
    if WANTED.load(Ordering::Relaxed) {
        tick();
    }
    // The loop spins while minimized: don't burn the battery.
    std::thread::sleep(Duration::from_millis(if WANTED.load(Ordering::Relaxed) { 15 } else { 100 }));
}

// ------------------------------------------------------------------ app side

/// Background state the app keeps between frames.
#[derive(Default)]
pub struct State {
    pub service_on: bool,
    last_text: String,
    last_check: Option<Instant>,
    bg_since: Option<Instant>,
    jobs_at_bg: u64,
    fails_at_bg: u64,
    notified_done: bool,
    notified_fail: bool,
    saved_jobs: u64,
    asked_permission: bool,
}


impl App {
    /// Background work: AI jobs only (nothing is drawn).
    pub fn background_tick(&mut self) {
        self.in_background = true;
        self.hosted.shared.lock().unwrap().in_background = true;
        self.mcp_poll();
        // Pictures need the screen: answer instead of leaving the AI waiting.
        for (id, _, reply) in std::mem::take(&mut self.pending_shots) {
            let _ = reply.send(serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": "NexusWorks is in the background, so no picture can be taken right now. Keep building and use scene_inspect to check; screenshots work again when the app is opened."}], "isError": true}}));
        }
        self.background_update(false);
        self.in_background = false;
    }

    /// Starts/stops the Android service and iOS background time, saves AI work and
    /// sends notifications. `foreground`: called from a drawn frame.
    pub fn background_update(&mut self, foreground: bool) {
        let link_on = self.hosted.running() || self.mcp.as_ref().map_or(false, |m| m.error.is_none());
        set_wanted(link_on);
        if self.bg.last_check.map_or(false, |t| t.elapsed() < Duration::from_millis(500)) {
            return;
        }
        self.bg.last_check = Some(Instant::now());
        let (jobs, fails, last_job, last_what, last_err) = {
            let sh = self.hosted.shared.lock().unwrap();
            (sh.jobs_done, sh.jobs_failed, sh.last_job, sh.tasks.back().map(|t| t.what.clone()).unwrap_or_default(), sh.last_error.clone())
        };
        // On whenever the AI link is on: the phone must keep NexusWorks running from the
        // moment the user leaves, even if the AI has not sent anything yet (Android
        // freezes background apps within seconds, and the service can only be started
        // while the app is on screen).
        let active = link_on;
        let busy = last_job.map_or(false, |t| t.elapsed() < Duration::from_secs(20));
        let text = if busy { format!("AI is building - {jobs} steps done. Last: {last_what}") } else { format!("AI link ready - {jobs} steps done. It keeps building if you leave the app.") };

        // Android: foreground service with a notification (started while on screen,
        // as Android 12+ requires).
        if active && !self.bg.service_on && foreground {
            self.bg.service_on = platform::service(&text, 1);
            self.bg.last_text = text.clone();
            if !self.bg.asked_permission {
                self.bg.asked_permission = true;
                platform::ask_notifications();
            }
        } else if !active && self.bg.service_on {
            platform::service("", 0);
            self.bg.service_on = false;
        } else if self.bg.service_on && text != self.bg.last_text {
            platform::service(&text, 3);
            self.bg.last_text = text.clone();
        }
        // iOS: extra time after leaving the screen.
        if let Some(remaining) = platform::keep_alive(active, foreground) {
            if remaining < 8.0 {
                if busy {
                    self.background_save(jobs);
                    platform::notify("AI building paused", "iOS only gives apps a short time in the background. Open NexusWorks and the AI carries on - nothing is lost.");
                }
                platform::end_keep_alive();
            }
        }

        if foreground {
            self.hosted.shared.lock().unwrap().in_background = false;
            self.bg.bg_since = None;
            return;
        }
        if self.bg.bg_since.is_none() {
            self.bg.bg_since = Some(Instant::now());
            self.bg.jobs_at_bg = jobs;
            self.bg.fails_at_bg = fails;
            self.bg.notified_done = false;
            self.bg.notified_fail = false;
        }
        // Keep the work safe: phones may close a background app at any time.
        let idle = last_job.map_or(true, |t| t.elapsed() > Duration::from_secs(3));
        if idle && jobs != self.bg.saved_jobs && jobs > self.bg.jobs_at_bg {
            self.background_save(jobs);
        }
        if fails > self.bg.fails_at_bg && !self.bg.notified_fail {
            self.bg.notified_fail = true;
            platform::notify("AI build hit a problem", &format!("{}. The AI can see the error and fix it.", last_err.chars().take(120).collect::<String>()));
        }
        if jobs > self.bg.jobs_at_bg && last_job.map_or(false, |t| t.elapsed() > Duration::from_secs(20)) && !self.bg.notified_done {
            self.bg.notified_done = true;
            let n = jobs - self.bg.jobs_at_bg;
            platform::notify("AI finished building", &format!("{n} steps done while you were away. Open NexusWorks to see the result."));
        }
        if jobs > self.bg.jobs_at_bg && busy && self.bg.notified_done {
            // More work after the last notice: notify again when it finishes.
            self.bg.notified_done = false;
            self.bg.jobs_at_bg = jobs.saturating_sub(1);
        }
    }

    fn background_save(&mut self, jobs: u64) {
        self.bg.saved_jobs = jobs;
        let name = self.current_file.clone().unwrap_or_else(|| "AI Build".to_string());
        match self.save_named(&name) {
            Ok(_) => crate::hosted::note_saved(&self.hosted.shared, &name),
            Err(e) => eprintln!("background save failed: {e}"),
        }
    }
}

// ------------------------------------------------------------------ platforms

#[cfg(target_os = "android")]
mod platform {
    use macroquad::miniquad::native::android::{self, ndk_sys};
    use std::ffi::CString;

    /// Calls MainActivity.nexusBackground(text, mode) (android/inject.java):
    /// 0 stop the service, 1 start it, 2 one-off notification, 3 update its text.
    pub fn call(text: &str, mode: i32) -> bool {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if env.is_null() || activity.is_null() {
                return false;
            }
            let clear = || {
                if ((**env).ExceptionCheck.unwrap())(env) != 0 {
                    ((**env).ExceptionClear.unwrap())(env);
                    true
                } else {
                    false
                }
            };
            let cls = ((**env).GetObjectClass.unwrap())(env, activity);
            let m = ((**env).GetMethodID.unwrap())(env, cls, c"nexusBackground".as_ptr(), c"(Ljava/lang/String;I)V".as_ptr());
            ((**env).DeleteLocalRef.unwrap())(env, cls);
            if clear() || m.is_null() {
                return false;
            }
            let c = CString::new(text.replace('\0', "")).unwrap_or_default();
            let js = ((**env).NewStringUTF.unwrap())(env, c.as_ptr());
            ((**env).CallVoidMethod.unwrap())(env, activity, m, js, mode as ndk_sys::jint);
            ((**env).DeleteLocalRef.unwrap())(env, js);
            !clear()
        }
    }

    pub fn service(text: &str, mode: i32) -> bool {
        call(text, mode)
    }
    pub fn notify(title: &str, body: &str) {
        call(&format!("{title}\n{body}"), 2);
    }
    pub fn ask_notifications() {}
    pub fn keep_alive(_active: bool, _foreground: bool) -> Option<f64> {
        None
    }
    pub fn end_keep_alive() {}
}

#[cfg(target_os = "ios")]
mod platform {
    pub use super::ios::{ask_notifications, end_keep_alive, keep_alive, notify};
    pub fn service(_text: &str, _mode: i32) -> bool {
        false
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod platform {
    // Desktop apps keep running when minimized: nothing to do.
    pub fn service(_text: &str, _mode: i32) -> bool {
        false
    }
    pub fn notify(_title: &str, _body: &str) {}
    pub fn ask_notifications() {}
    pub fn keep_alive(_active: bool, _foreground: bool) -> Option<f64> {
        None
    }
    pub fn end_keep_alive() {}
}

#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::{c_char, c_void, CString};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    type Id = *mut c_void;
    type Sel = *const c_void;

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }
    #[link(name = "UserNotifications", kind = "framework")]
    extern "C" {}
    extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(queue: *const c_void, ctx: *mut c_void, f: extern "C" fn(*mut c_void));
        static _NSConcreteGlobalBlock: c_void;
    }

    /// UIBackgroundTaskIdentifier of the running background task (0: none).
    static TASK: AtomicUsize = AtomicUsize::new(0);
    static PENDING: AtomicBool = AtomicBool::new(false);

    unsafe fn sel(s: &std::ffi::CStr) -> Sel {
        sel_registerName(s.as_ptr())
    }
    unsafe fn cls(s: &std::ffi::CStr) -> Id {
        objc_getClass(s.as_ptr())
    }
    unsafe fn msg<F>() -> F {
        std::mem::transmute_copy(&(objc_msgSend as unsafe extern "C" fn()))
    }
    unsafe fn nsstring(s: &str) -> Id {
        let c = CString::new(s.replace('\0', "")).unwrap_or_default();
        let f: extern "C" fn(Id, Sel, *const c_char) -> Id = msg();
        f(cls(c"NSString"), sel(c"stringWithUTF8String:"), c.as_ptr())
    }
    unsafe fn ui_app() -> Id {
        let f: extern "C" fn(Id, Sel) -> Id = msg();
        f(cls(c"UIApplication"), sel(c"sharedApplication"))
    }

    extern "C" fn pump_tick(_: *mut c_void) {
        PENDING.store(false, Ordering::SeqCst);
        super::tick();
    }

    /// While the app is in the background, runs AI jobs on the main thread (where the
    /// app lives) through GCD. iOS freezes this thread too once its time is up.
    pub fn spawn_pump() {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_millis(40));
            if super::WANTED.load(Ordering::Relaxed) && super::in_background() && TASK.load(Ordering::SeqCst) != 0 && !PENDING.swap(true, Ordering::SeqCst) {
                unsafe { dispatch_async_f(std::ptr::addr_of!(_dispatch_main_q), std::ptr::null_mut(), pump_tick) };
            }
        });
    }

    /// Begins a background task while an AI is active (only from the foreground, as
    /// iOS wants) and returns the background time left while one runs.
    pub fn keep_alive(active: bool, foreground: bool) -> Option<f64> {
        unsafe {
            let app = ui_app();
            if app.is_null() {
                return None;
            }
            let t = TASK.load(Ordering::SeqCst);
            if t == 0 {
                if active && foreground {
                    let f: extern "C" fn(Id, Sel, Id, Id) -> usize = msg();
                    let id = f(app, sel(c"beginBackgroundTaskWithName:expirationHandler:"), nsstring("AI building"), std::ptr::null_mut());
                    TASK.store(id, Ordering::SeqCst);
                }
                return None;
            }
            if !active {
                end_keep_alive();
                return None;
            }
            if foreground {
                return None;
            }
            let f: extern "C" fn(Id, Sel) -> f64 = msg();
            Some(f(app, sel(c"backgroundTimeRemaining")))
        }
    }

    pub fn end_keep_alive() {
        let t = TASK.swap(0, Ordering::SeqCst);
        if t != 0 {
            unsafe {
                let f: extern "C" fn(Id, Sel, usize) = msg();
                f(ui_app(), sel(c"endBackgroundTask:"), t);
            }
        }
    }

    // A global (static) Objective-C block: requestAuthorization needs a completion handler.
    #[repr(C)]
    struct BlockDesc {
        reserved: usize,
        size: usize,
    }
    #[repr(C)]
    struct Block {
        isa: *const c_void,
        flags: i32,
        reserved: i32,
        invoke: extern "C" fn(*mut Block, bool, Id),
        desc: *const BlockDesc,
    }
    extern "C" fn granted(_: *mut Block, _: bool, _: Id) {}
    static DESC: BlockDesc = BlockDesc { reserved: 0, size: std::mem::size_of::<Block>() };

    unsafe fn center() -> Id {
        let f: extern "C" fn(Id, Sel) -> Id = msg();
        let c = cls(c"UNUserNotificationCenter");
        if c.is_null() {
            return std::ptr::null_mut();
        }
        f(c, sel(c"currentNotificationCenter"))
    }

    /// Asks once for permission to show notifications (alert + sound).
    pub fn ask_notifications() {
        unsafe {
            let c = center();
            if c.is_null() {
                return;
            }
            let block = Box::leak(Box::new(Block { isa: std::ptr::addr_of!(_NSConcreteGlobalBlock), flags: 1 << 28, reserved: 0, invoke: granted, desc: &DESC }));
            let f: extern "C" fn(Id, Sel, usize, *mut Block) = msg();
            f(c, sel(c"requestAuthorizationWithOptions:completionHandler:"), 4 | 2, block);
        }
    }

    /// Shows a notification now (only appears while the app is not on screen).
    pub fn notify(title: &str, body: &str) {
        unsafe {
            let c = center();
            let content_cls = cls(c"UNMutableNotificationContent");
            if c.is_null() || content_cls.is_null() {
                return;
            }
            let f0: extern "C" fn(Id, Sel) -> Id = msg();
            let f1: extern "C" fn(Id, Sel, Id) = msg();
            let content = f0(f0(content_cls, sel(c"alloc")), sel(c"init"));
            f1(content, sel(c"setTitle:"), nsstring(title));
            f1(content, sel(c"setBody:"), nsstring(body));
            let sound = f0(cls(c"UNNotificationSound"), sel(c"defaultSound"));
            f1(content, sel(c"setSound:"), sound);
            let fr: extern "C" fn(Id, Sel, Id, Id, Id) -> Id = msg();
            let req = fr(cls(c"UNNotificationRequest"), sel(c"requestWithIdentifier:content:trigger:"), nsstring(&format!("nexus-ai-{title}")), content, std::ptr::null_mut());
            let fa: extern "C" fn(Id, Sel, Id, Id) = msg();
            fa(c, sel(c"addNotificationRequest:withCompletionHandler:"), req, std::ptr::null_mut());
            f0(content, sel(c"release"));
        }
    }
}

// ------------------------------------------------------------------ AI activity UI

fn ago(at: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let d = now.saturating_sub(at);
    if d < 60 {
        format!("{d}s ago")
    } else if d < 3600 {
        format!("{}m ago", d / 60)
    } else if d < 86400 {
        format!("{}h ago", d / 3600)
    } else {
        format!("{}d ago", d / 86400)
    }
}

impl App {
    /// "AI building: 12 steps - create Roof" while an AI is working (3D view header).
    pub fn ai_progress_line(&self) -> Option<String> {
        let sh = self.hosted.shared.lock().unwrap();
        let recent = sh.last_job.map_or(false, |t| t.elapsed() < Duration::from_secs(6));
        if sh.current.is_none() && !recent {
            return None;
        }
        let what = sh.tasks.back().map(|t| t.what.clone()).unwrap_or_default();
        let what: String = what.chars().take(48).collect();
        Some(format!("AI building - {} steps done - {what}", sh.jobs_done))
    }

    /// AI activity list in Preferences > Connect AI. Returns the new y.
    pub fn draw_ai_activity(&mut self, x: f32, mut y: f32, tw: f32) -> f32 {
        use crate::gfx::*;
        use macroquad::prelude::*;
        let s = self.s();
        let fs = self.fs();
        let rh = 30.0 * s;
        self.fonts.draw("Background building", x, y, fs * 0.95, Theme::text());
        y += 20.0 * s;
        let bg_lines: &[&str] = if cfg!(target_os = "ios") {
            &[
                "Leave the app and the AI keeps going for as long as iOS allows",
                "(about 30 s). Then it saves, notifies you, and carries on the",
                "moment you open NexusWorks again - nothing is lost or done twice.",
            ]
        } else {
            &[
                "Leave the app and the AI keeps building. A notification shows",
                "while it works and tells you when it is finished. Your work is",
                "saved as it goes. Screenshots and renders wait for the app.",
            ]
        };
        for l in bg_lines {
            self.fonts.draw_fit(l, x, y, fs * 0.82, tw, Theme::text_dim());
            y += 18.0 * s;
        }
        y += 10.0 * s;
        let (tasks, current, done, failed) = {
            let sh = self.hosted.shared.lock().unwrap();
            (sh.tasks.iter().rev().take(10).cloned().collect::<Vec<_>>(), sh.current.clone(), sh.jobs_done, sh.jobs_failed)
        };
        self.fonts.draw(&format!("AI activity  ({done} jobs this session, {failed} with errors)"), x, y, fs * 0.95, Theme::text());
        y += 10.0 * s;
        let bw = (tw - 8.0 * s) / 2.0;
        if self.button(Rect::new(x, y, bw, rh), "Cancel waiting jobs", false) {
            let n = self.cancel_waiting_jobs();
            self.toast(if n == 0 { "No AI jobs are waiting".to_string() } else { format!("Cancelled {n} waiting AI job(s)") });
        }
        if self.button(Rect::new(x + bw + 8.0 * s, y, bw, rh), "Clear list", false) {
            self.hosted.shared.lock().unwrap().clear_tasks();
        }
        y += rh + 14.0 * s;
        if tasks.is_empty() {
            self.fonts.draw_fit("Nothing yet. Jobs from ChatGPT, Claude, Gemini... show here.", x, y, fs * 0.85, tw, Theme::text_dim());
            y += 22.0 * s;
        }
        for t in tasks {
            let col = match t.status.as_str() {
                "done" => hex(0x6cc070),
                "running" => hex(0x8fd0ff),
                "partly done" | "queued" => hex(0xe0b050),
                "interrupted" => hex(0xb0a0d0),
                _ => hex(0xe06060),
            };
            let st = if current.as_deref() == Some(t.id.as_str()) { "running".to_string() } else { t.status.clone() };
            draw_circle(x + 5.0 * s, y, 4.0 * s, col);
            let right = format!("{}{}", st, if t.failed > 0 { format!(" ({} failed)", t.failed) } else { String::new() });
            let rw = self.fonts.width(&right, fs * 0.8) + 4.0 * s;
            self.fonts.draw_fit(&t.what, x + 16.0 * s, y, fs * 0.85, tw - rw - 70.0 * s, Theme::text());
            self.fonts.draw(&ago(t.at), x + tw - rw - 62.0 * s, y, fs * 0.75, Theme::text_dim());
            self.fonts.draw(&right, x + tw - rw, y, fs * 0.8, col);
            y += 18.0 * s;
            if !t.error.is_empty() {
                self.fonts.draw_fit(&t.error, x + 16.0 * s, y, fs * 0.75, tw - 16.0 * s, hex(0xe08080));
                y += 16.0 * s;
            }
            y += 4.0 * s;
        }
        y + 10.0 * s
    }

    /// Answers every AI job still waiting to run with "cancelled" (they are not run).
    pub fn cancel_waiting_jobs(&mut self) -> usize {
        let mut n = 0;
        for rx in [self.mcp.as_ref().and_then(|m| m.rx.as_ref()), self.hosted.rx.as_ref()].into_iter().flatten() {
            while let Ok(r) = rx.try_recv() {
                let id = r.msg.get("id").cloned().unwrap_or(serde_json::Value::Null);
                let _ = r.reply.send(serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": "Cancelled in NexusWorks by the user"}}));
                n += 1;
            }
        }
        self.hosted.shared.lock().unwrap().queued.clear();
        n
    }
}
